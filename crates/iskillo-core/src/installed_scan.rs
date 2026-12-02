//! Reading what's installed for Check my setup, and saying what couldn't be
//! read.
//!
//! The Safety Check reads a fresh copy of a Source (`safety/tree.rs`). What's
//! installed is different: folders link elsewhere, anyone may have edited
//! them, and "checked" must mean checked. So this reads an installed folder
//! into the same [`Tree`] the rules scan, each file read the way the Safety
//! Check reads it ([`TreeFile::read`]: text whatever its encoding, other
//! readings without invisible characters and escapes, archives, programs and
//! unknown files told apart), and reports everything it didn't read:
//!
//! - only the first [`MAX_BYTES`] of a file are read; the rest is cut, as past
//!   the Safety Check's limit, and the rules report it;
//! - only regular files are opened (never a device or a named pipe), and
//!   links are followed only inside the folder;
//! - a settings file the rules look for hooks in must parse.
//!
//! It's the bounded reader for Project files too (a Project's own Skills and
//! Plugin files): nothing is read through a link that leaves the folder being
//! read, and no file past its first [`MAX_BYTES`].

use crate::safety::tree::{self, Tree, TreeFile};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// How much of one file is read.
const MAX_BYTES: u64 = 1024 * 1024;

/// How many files of one folder are read. Links inside it can make it look
/// far bigger than it is.
const MAX_FILES: usize = 5_000;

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

/// Why something wasn't read. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    /// The system wouldn't let iskillo read it, or it isn't there.
    Unreadable,
    /// It's a link to something outside the folder.
    LinkLeavesItem,
    /// It's where hooks or servers are set up, but it doesn't parse.
    NotUnderstood,
    /// The folder has too many files, or too many folders inside folders, to
    /// read them all; this is where reading stopped.
    TooMuch,
    /// Not a file or a folder (a device, a socket).
    Special,
    /// A repository's own `.git` folder.
    GitFolder,
    /// A link to something that's gone.
    BrokenLink,
    /// An OpenCode Plugin that OpenCode installs as a package itself: its code
    /// isn't in a folder iskillo reads.
    Package,
}

impl SkipReason {
    /// Whether something skipped for this can be expected, rather than a sign
    /// it should be looked at.
    pub(crate) fn ordinary(self) -> bool {
        matches!(self, SkipReason::GitFolder | SkipReason::BrokenLink)
    }
}

/// An installed folder (or file), read for the rules.
pub(crate) struct Reading {
    pub(crate) tree: Tree,
    /// What wasn't read, in order. Files that were read but can't be checked
    /// (a program, an archive, a file cut short) aren't here: the rules
    /// report them, as the Safety Check does.
    pub(crate) skipped: Vec<(PathBuf, SkipReason)>,
}

impl Reading {
    fn new() -> Reading {
        Reading {
            tree: Tree::new(Vec::new()),
            skipped: Vec::new(),
        }
    }

    fn finish(mut self) -> Reading {
        self.tree.files.sort_by(|a, b| a.path.cmp(&b.path));
        tree::mark_python_caches(&mut self.tree.files);
        self.skipped.sort();
        self.skipped.dedup();
        self
    }
}

/// Reads everything in `root` (canonical). Paths in the tree start with
/// `prefix`.
pub(crate) fn read(root: &Path, prefix: &str) -> Reading {
    let mut reading = Reading::new();
    let mut above = vec![root.to_path_buf()];
    read_folder(root, root, prefix, &mut above, &mut reading);
    reading.finish()
}

/// Reads the one file `file` (canonical; an OpenCode Plugin that's a file)
/// as `name`. It's opened only when it's a regular file.
pub(crate) fn read_one(file: &Path, name: &str) -> Reading {
    let mut reading = Reading::new();
    match fs::metadata(file) {
        Ok(meta) if meta.is_file() => {
            read_file(file, file, name.to_owned(), name.to_owned(), &mut reading);
        }
        Ok(_) => reading
            .skipped
            .push((file.to_path_buf(), SkipReason::Special)),
        Err(_) => reading
            .skipped
            .push((file.to_path_buf(), SkipReason::Unreadable)),
    }
    reading.finish()
}

/// Reads `folder`, reached as `prefix`; `above` holds the real folders on the
/// way to it, itself last.
fn read_folder(
    root: &Path,
    folder: &Path,
    prefix: &str,
    above: &mut Vec<PathBuf>,
    reading: &mut Reading,
) {
    if above.len() > MAX_DEPTH {
        reading
            .skipped
            .push((folder.to_path_buf(), SkipReason::TooMuch));
        return;
    }
    let Ok(listing) = fs::read_dir(folder) else {
        reading
            .skipped
            .push((folder.to_path_buf(), SkipReason::Unreadable));
        return;
    };
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in listing {
        match entry {
            Ok(entry) => entries.push(entry.path()),
            Err(_) => reading
                .skipped
                .push((folder.to_path_buf(), SkipReason::Unreadable)),
        }
    }
    entries.sort();
    for path in entries {
        if reading.tree.files.len() >= MAX_FILES {
            reading.skipped.push((path, SkipReason::TooMuch));
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tree_path = format!("{prefix}{name}");
        let real = match dunce::canonicalize(&path) {
            Ok(real) => real,
            Err(e) => {
                let linked = fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink());
                let reason = match e.kind() {
                    ErrorKind::NotFound if linked => SkipReason::BrokenLink,
                    _ => SkipReason::Unreadable,
                };
                reading.skipped.push((path, reason));
                continue;
            }
        };
        if !real.starts_with(root) {
            reading.skipped.push((path, SkipReason::LinkLeavesItem));
            continue;
        }
        let Ok(meta) = fs::metadata(&real) else {
            reading.skipped.push((path, SkipReason::Unreadable));
            continue;
        };
        if meta.is_dir() {
            if name == ".git" {
                reading.skipped.push((path, SkipReason::GitFolder));
            } else if !above.contains(&real) {
                above.push(real);
                read_folder(root, &path, &format!("{tree_path}/"), above, reading);
                above.pop();
            }
        } else if meta.is_file() {
            read_file(&path, &real, name, tree_path, reading);
        } else {
            reading.skipped.push((path, SkipReason::Special));
        }
    }
}

/// Reads the regular file `real` (reached as `path`) into the tree the way
/// the Safety Check reads a file. Past [`MAX_BYTES`] it's cut, which the
/// rules report.
fn read_file(path: &Path, real: &Path, name: String, tree_path: String, reading: &mut Reading) {
    let mut bytes = Vec::new();
    let read = File::open(real).and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if read.is_err() {
        reading
            .skipped
            .push((path.to_path_buf(), SkipReason::Unreadable));
        return;
    }
    let cut = bytes.len() as u64 > MAX_BYTES;
    bytes.truncate(MAX_BYTES as usize);
    let file = TreeFile::read(tree_path, &bytes, cut);
    let parses = || {
        file.text
            .as_deref()
            .is_some_and(|text| crate::parse::json::<serde_json::Value>(text).is_ok())
    };
    // A cut file is reported by the rules already.
    if UNDERSTOOD.contains(&name.as_str()) && !cut && !parses() {
        reading
            .skipped
            .push((path.to_path_buf(), SkipReason::NotUnderstood));
    }
    reading.tree.files.push(file);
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
        if seen.len() > MAX_FILES {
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
