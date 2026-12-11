//! Reading what's installed for Check my setup, and saying what couldn't be
//! read.
//!
//! The Safety Check reads a fresh copy of a Source (`safety/tree.rs`). What's
//! installed is different: folders link elsewhere, anyone may have edited
//! them, and "checked" must mean checked. So this reads an installed folder
//! into the same [`Tree`] the rules scan, each file read the way the Safety
//! Check reads it ([`TreeFile::read`]: text whatever its encoding, other
//! readings without invisible characters and escapes, archives, programs and
//! unknown files told apart), and reports everything it didn't read. It's
//! bounded whatever the folder holds:
//!
//! - only regular files are opened (never a device or a named pipe), and
//!   links are followed only inside the folder;
//! - each real folder and each real file is read once, however many links
//!   lead to it;
//! - at most [`MAX_BYTES`] of a file, [`MAX_READ_BYTES`] in all and
//!   [`MAX_ENTRIES`] files and folders are read, [`MAX_DEPTH`] folders deep.
//!   Past a limit the file (or the first one left) is cut, as past the Safety
//!   Check's limit, and the rules rate it high risk. The files Harnesses look
//!   for hooks and servers in are read first, so padding can't push them out;
//! - a settings file the rules look for hooks in must parse.
//!
//! It's the bounded reader for Project files too (a Project's own Skills and
//! Plugin files).

use crate::safety::tree::{self, Tree, TreeFile};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// How much of one file is read.
const MAX_BYTES: u64 = 1024 * 1024;

/// How much is read in all, for one installed folder: the Safety Check's
/// limit for a Source. Files reached again through links count again.
const MAX_READ_BYTES: u64 = 32 * 1024 * 1024;

/// How many files and folders of one installed folder are read.
const MAX_ENTRIES: usize = 5_000;

/// How many folders deep a folder is read.
const MAX_DEPTH: usize = 32;

/// How many folders below a Skills folder Codex and OpenCode look for a
/// `SKILL.md`.
const SKILL_SEARCH_DEPTH: usize = 6;

/// Settings the rules look for hooks and servers in.
const UNDERSTOOD: &[&str] = &[
    "plugin.json",
    "hooks.json",
    ".mcp.json",
    "settings.json",
    "settings.local.json",
];

/// Where Harnesses look for hooks, servers and instructions in a Plugin or a
/// Skill: read before anything else.
const FIRST: &[&str] = &[
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
    "hooks/hooks.json",
    ".mcp.json",
    ".lsp.json",
    "monitors/monitors.json",
    "settings.json",
    "SKILL.md",
];

/// Why something wasn't read. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    /// The system wouldn't let iskillo read it, or it isn't there.
    Unreadable,
    /// It's a link to something outside the folder.
    LinkLeavesItem,
    /// It's where hooks or servers are set up, but it doesn't parse; or an
    /// MCP Server's definition says neither how it starts nor where it is.
    NotUnderstood,
    /// Not a file or a folder (a device, a socket).
    Special,
    /// A repository's own `.git` folder.
    GitFolder,
    /// A link to something that's gone.
    BrokenLink,
    /// An OpenCode Plugin that OpenCode installs as a package itself: its code
    /// isn't in a folder iskillo reads.
    Package,
    /// A claude.ai connector: it's defined in the user's account, not on this
    /// computer.
    Connector,
}

impl SkipReason {
    /// Whether something skipped for this can be expected, rather than a sign
    /// it should be looked at.
    pub(crate) fn ordinary(self) -> bool {
        matches!(
            self,
            SkipReason::GitFolder | SkipReason::BrokenLink | SkipReason::Connector
        )
    }
}

/// An installed folder (or file), read for the rules.
pub(crate) struct Reading {
    pub(crate) tree: Tree,
    /// What wasn't read, in order. Files that were read but can't be checked
    /// (a program, an archive, a file cut short or past a limit) aren't
    /// here: the rules report them, as the Safety Check does.
    pub(crate) skipped: Vec<(PathBuf, SkipReason)>,
}

/// One folder being read.
struct Reader<'a> {
    /// Canonical.
    root: &'a Path,
    reading: Reading,
    /// The real folders read already.
    folders: HashSet<PathBuf>,
    /// The bytes read of each real file, and whether that's all of it.
    files: HashMap<PathBuf, (Rc<[u8]>, bool)>,
    /// The tree paths read already.
    paths: HashSet<String>,
    /// Files and folders read so far.
    entries: usize,
    /// Whether the limit on entries was reached: reading has stopped.
    full: bool,
    /// Bytes left to read.
    left: u64,
}

impl<'a> Reader<'a> {
    fn new(root: &'a Path) -> Reader<'a> {
        Reader {
            root,
            reading: Reading {
                tree: Tree::new(Vec::new()),
                skipped: Vec::new(),
            },
            folders: HashSet::from([root.to_path_buf()]),
            files: HashMap::new(),
            paths: HashSet::new(),
            entries: 0,
            full: false,
            left: MAX_READ_BYTES,
        }
    }

    fn finish(self) -> Reading {
        let mut reading = self.reading;
        reading.tree.files.sort_by(|a, b| a.path.cmp(&b.path));
        tree::mark_python_caches(&mut reading.tree.files);
        reading.skipped.sort();
        reading.skipped.dedup();
        reading
    }

    fn skip(&mut self, path: &Path, reason: SkipReason) {
        self.reading.skipped.push((path.to_path_buf(), reason));
    }

    /// `tree_path` past a limit: listed as cut short, which the rules rate
    /// high risk, as the Safety Check does.
    fn past_limit(&mut self, tree_path: String) {
        self.paths.insert(tree_path.clone());
        self.reading
            .tree
            .files
            .push(TreeFile::read(tree_path, &[], true));
    }

    /// Counts one more file or folder. False, and the first one past the
    /// limit listed as cut, when there's no room left.
    fn room(&mut self, tree_path: &str) -> bool {
        if self.full {
            return false;
        }
        if self.entries >= MAX_ENTRIES {
            self.full = true;
            self.past_limit(tree_path.to_owned());
            return false;
        }
        self.entries += 1;
        true
    }

    /// Reads `folder`, reached as `prefix`, `depth` folders down.
    fn folder(&mut self, folder: &Path, prefix: &str, depth: usize) {
        let Ok(listing) = fs::read_dir(folder) else {
            self.skip(folder, SkipReason::Unreadable);
            return;
        };
        let mut entries: Vec<PathBuf> = Vec::new();
        for entry in listing {
            match entry {
                Ok(entry) => entries.push(entry.path()),
                Err(_) => self.skip(folder, SkipReason::Unreadable),
            }
        }
        entries.sort();
        for path in entries {
            if self.full {
                return;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.entry(&path, &name, format!("{prefix}{name}"), depth);
        }
    }

    /// Reads the file or folder `path`, called `name`, as `tree_path`.
    fn entry(&mut self, path: &Path, name: &str, tree_path: String, depth: usize) {
        if self.paths.contains(&tree_path) {
            return;
        }
        let real = match dunce::canonicalize(path) {
            Ok(real) => real,
            Err(e) => {
                let linked = fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
                let reason = match e.kind() {
                    ErrorKind::NotFound if linked => SkipReason::BrokenLink,
                    _ => SkipReason::Unreadable,
                };
                self.skip(path, reason);
                return;
            }
        };
        if !real.starts_with(self.root) {
            self.skip(path, SkipReason::LinkLeavesItem);
            return;
        }
        let Ok(meta) = fs::metadata(&real) else {
            self.skip(path, SkipReason::Unreadable);
            return;
        };
        if meta.is_dir() {
            if name == ".git" {
                self.skip(path, SkipReason::GitFolder);
            } else if depth >= MAX_DEPTH {
                self.past_limit(tree_path);
            } else if !self.folders.contains(&real) && self.room(&tree_path) {
                // Its files are read once, under the first path that reaches
                // it.
                self.folders.insert(real);
                self.folder(path, &format!("{tree_path}/"), depth + 1);
            }
        } else if meta.is_file() {
            if self.room(&tree_path) {
                self.file(path, &real, name, tree_path);
            }
        } else {
            self.skip(path, SkipReason::Special);
        }
    }

    /// Reads the regular file `real` (reached as `path`) into the tree the
    /// way the Safety Check reads a file. Past [`MAX_BYTES`], or the bytes
    /// left, it's cut, which the rules report. A file read already isn't read
    /// again.
    fn file(&mut self, path: &Path, real: &Path, name: &str, tree_path: String) {
        self.paths.insert(tree_path.clone());
        if self.left == 0 {
            self.past_limit(tree_path);
            return;
        }
        let (bytes, whole) = match self.files.get(real) {
            Some(read) => read.clone(),
            None => {
                let cap = MAX_BYTES.min(self.left);
                let mut bytes = Vec::new();
                let read = File::open(real).and_then(|f| f.take(cap + 1).read_to_end(&mut bytes));
                if read.is_err() {
                    self.skip(path, SkipReason::Unreadable);
                    return;
                }
                let whole = bytes.len() as u64 <= cap;
                bytes.truncate(cap as usize);
                let read: (Rc<[u8]>, bool) = (bytes.into(), whole);
                self.files.insert(real.to_path_buf(), read.clone());
                read
            }
        };
        let kept = bytes.len().min(self.left as usize);
        let cut = !whole || kept < bytes.len();
        self.left -= kept as u64;
        let file = TreeFile::read(tree_path, &bytes[..kept], cut);
        let parses = || {
            file.text
                .as_deref()
                .is_some_and(|text| crate::parse::json::<serde_json::Value>(text).is_ok())
        };
        // A cut file is reported by the rules already.
        if UNDERSTOOD.contains(&name) && !cut && !parses() {
            self.skip(path, SkipReason::NotUnderstood);
        }
        self.reading.tree.files.push(file);
    }
}

/// Reads everything in `root` (canonical). Paths in the tree start with
/// `prefix`.
pub(crate) fn read(root: &Path, prefix: &str) -> Reading {
    let mut reader = Reader::new(root);
    for first in FIRST {
        let path = first
            .split('/')
            .fold(root.to_path_buf(), |p, part| p.join(part));
        if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_dir()) {
            let name = first.rsplit('/').next().unwrap_or(first);
            reader.entry(&path, name, format!("{prefix}{first}"), 0);
        }
    }
    reader.folder(root, prefix, 0);
    reader.finish()
}

/// Reads the one file `file` (canonical; an OpenCode Plugin that's a file)
/// as `name`. It's opened only when it's a regular file.
pub(crate) fn read_one(file: &Path, name: &str) -> Reading {
    read_as(file, name)
}

/// Reads the one file `file` (canonical) as `tree_path`: a settings file as
/// where its AI tool keeps it (`.claude/settings.json`), so the rules read it
/// as that tool's settings. It's opened only when it's a regular file.
pub(crate) fn read_as(file: &Path, tree_path: &str) -> Reading {
    let name = tree_path.rsplit('/').next().unwrap_or(tree_path);
    let mut reader = Reader::new(file);
    match fs::metadata(file) {
        Ok(meta) if meta.is_file() => {
            reader.file(file, file, name, tree_path.to_owned());
        }
        Ok(_) => reader.skip(file, SkipReason::Special),
        Err(_) => reader.skip(file, SkipReason::Unreadable),
    }
    reader.finish()
}

/// Whether an AI tool may load something from `folder`: a `SKILL.md` as deep
/// as any of them looks, or a Plugin manifest. Yes when that can't be told.
pub(crate) fn may_load(folder: &Path) -> bool {
    let mut found = false;
    let complete = visit(folder, &mut |dir| {
        found = found || holds_skill(dir) || holds_manifest(dir);
        !found
    });
    found || !complete
}

/// Every folder with a `SKILL.md` in the Skills folder `folder`, as deep as
/// Codex and OpenCode look.
pub(crate) fn skill_folders(folder: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    visit(folder, &mut |dir| {
        if holds_skill(dir) {
            folders.push(dir.to_path_buf());
        }
        true
    });
    folders
}

fn holds_skill(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join("SKILL.md")).is_ok()
}

fn holds_manifest(dir: &Path) -> bool {
    [".claude-plugin", ".codex-plugin"]
        .iter()
        .any(|folder| fs::symlink_metadata(dir.join(folder).join("plugin.json")).is_ok())
}

/// Calls `each` with `folder` and the folders inside it (through links too),
/// as deep as Skills are looked for, until it returns false. Returns whether
/// every folder could be looked into.
fn visit(folder: &Path, each: &mut dyn FnMut(&Path) -> bool) -> bool {
    let mut complete = true;
    let mut seen = BTreeSet::new();
    let mut next = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, depth)) = next.pop() {
        let Ok(real) = dunce::canonicalize(&dir) else {
            complete = false;
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        if seen.len() > MAX_ENTRIES {
            return false;
        }
        if !each(&dir) {
            return complete;
        }
        if depth == SKILL_SEARCH_DEPTH {
            continue;
        }
        let Ok(listing) = fs::read_dir(&dir) else {
            complete = false;
            continue;
        };
        for entry in listing.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                next.push((path, depth + 1));
            }
        }
    }
    complete
}
