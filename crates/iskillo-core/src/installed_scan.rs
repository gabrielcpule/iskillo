//! Reading what's installed for Check my setup, and saying what couldn't be
//! read.
//!
//! The Safety Check reads a fresh copy of a Source (`safety/tree.rs`). What's
//! installed is different: folders link elsewhere, anyone may have edited
//! them, and "checked" must mean checked. So this reads an installed folder
//! into the same [`Tree`] the rules scan, and reports every file it didn't
//! (fully) read:
//!
//! - text is read whatever its encoding: a stray byte doesn't hide the rest,
//!   UTF-16 is decoded, and NUL bytes in scripts, instructions and settings
//!   are dropped, as shells do;
//! - only the first [`MAX_BYTES`] of a file are scanned;
//! - links are followed only inside the folder;
//! - a settings file the rules look for hooks in must parse.

use crate::safety::tree::{Tree, TreeFile};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// How much of one file is scanned.
const MAX_BYTES: u64 = 1024 * 1024;

/// How many files of one folder are read. Links inside it can make it look
/// far bigger than it is.
const MAX_FILES: usize = 5_000;

/// How many folders deep a folder is read.
const MAX_DEPTH: usize = 32;

/// How many folders below a Skills folder Codex and OpenCode look for a
/// `SKILL.md`.
const SKILL_SEARCH_DEPTH: usize = 6;

/// Text the rules read whatever bytes are in it: scripts, instructions and
/// settings.
const TEXT_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "ps1", "psm1", "bat", "cmd", "py", "js", "mjs", "cjs", "ts",
    "mts", "cts", "rb", "pl", "php", "lua", "md", "mdc", "markdown", "txt", "json", "jsonc",
    "toml", "yaml", "yml", "ini",
];

/// Settings the rules look for hooks and servers in.
const UNDERSTOOD: &[&str] = &[
    "plugin.json",
    "hooks.json",
    ".mcp.json",
    "settings.json",
    "settings.local.json",
];

/// Why a file wasn't (fully) read. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    /// The system wouldn't let iskillo read it.
    Unreadable,
    /// It's a link to something outside the folder.
    LinkLeavesItem,
    /// Only its start was scanned: it's too large.
    OnlyTheStart,
    /// It's where hooks or servers are set up, but it doesn't parse.
    NotUnderstood,
    /// The folder has too many files, or too many folders inside folders, to
    /// read them all; this is where reading stopped.
    TooMuch,
    /// Not a file or a folder (a device, a socket).
    Special,
    /// A picture, an archive or another file that isn't text.
    NotText,
    /// A repository's own `.git` folder.
    GitFolder,
    /// A link to something that's gone.
    BrokenLink,
}

impl SkipReason {
    /// Whether a file skipped for this can be expected, rather than a sign
    /// something should be looked at.
    pub(crate) fn ordinary(self) -> bool {
        matches!(
            self,
            SkipReason::NotText | SkipReason::GitFolder | SkipReason::BrokenLink
        )
    }
}

/// An installed folder, read for the rules.
pub(crate) struct Reading {
    pub(crate) tree: Tree,
    /// What wasn't (fully) read, in order.
    pub(crate) skipped: Vec<(PathBuf, SkipReason)>,
    /// Files with no text that rules can read, by their path in `tree`:
    /// skipped too, unless the rules report them as programs.
    not_text: Vec<(String, PathBuf)>,
}

impl Reading {
    /// Adds the files that weren't text to [`Reading::skipped`], apart from
    /// `programs`, which the rules report on their own.
    pub(crate) fn settle(&mut self, programs: &[String]) {
        for (path, file) in std::mem::take(&mut self.not_text) {
            if !programs.contains(&path) {
                self.skipped.push((file, SkipReason::NotText));
            }
        }
        self.skipped.sort();
        self.skipped.dedup();
    }
}

/// Reads everything in `root` (canonical). Paths in the tree start with
/// `prefix`.
pub(crate) fn read(root: &Path, prefix: &str) -> Reading {
    let mut reading = Reading {
        tree: Tree { files: Vec::new() },
        skipped: Vec::new(),
        not_text: Vec::new(),
    };
    let mut above = vec![root.to_path_buf()];
    read_folder(root, root, prefix, &mut above, &mut reading);
    reading.tree.files.sort_by(|a, b| a.path.cmp(&b.path));
    reading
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

fn read_file(path: &Path, real: &Path, name: String, tree_path: String, reading: &mut Reading) {
    let mut bytes = Vec::new();
    let read = File::open(real).and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if read.is_err() {
        reading
            .skipped
            .push((path.to_path_buf(), SkipReason::Unreadable));
        return;
    }
    let whole = bytes.len() as u64 <= MAX_BYTES;
    bytes.truncate(MAX_BYTES as usize);
    let text = text_of(&name, &bytes);
    match &text {
        None => reading
            .not_text
            .push((tree_path.clone(), path.to_path_buf())),
        Some(_) if !whole => reading
            .skipped
            .push((path.to_path_buf(), SkipReason::OnlyTheStart)),
        Some(text) => {
            let understood = !UNDERSTOOD.contains(&name.as_str())
                || serde_json::from_str::<serde_json::Value>(text).is_ok();
            if !understood {
                reading
                    .skipped
                    .push((path.to_path_buf(), SkipReason::NotUnderstood));
            }
        }
    }
    bytes.truncate(8192);
    reading.tree.files.push(TreeFile {
        path: tree_path,
        head: bytes,
        text,
    });
}

/// A file's text, when it's text or something that's run or read as text.
fn text_of(name: &str, bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return text_of(name, rest);
    }
    for (mark, unit) in [
        ([0xff, 0xfe], u16::from_le_bytes as fn([u8; 2]) -> u16),
        ([0xfe, 0xff], u16::from_be_bytes),
    ] {
        if let Some(rest) = bytes.strip_prefix(&mark) {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| unit(*pair))
                .collect();
            return Some(String::from_utf16_lossy(&units));
        }
    }
    if !bytes.contains(&0) {
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    if bytes.starts_with(b"#!") || TEXT_EXTENSIONS.contains(&extension.as_str()) {
        let kept: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
        return Some(String::from_utf8_lossy(&kept).into_owned());
    }
    None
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
