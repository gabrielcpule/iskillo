//! The files in a folder, read once, as data.
//!
//! Every file is listed, and whatever isn't read in full says so
//! ([`Tree::not_checked`]): nothing is skipped silently. What is read is
//! limited in total ([`MAX_READ_BYTES`]), small files first, so padding can't
//! push out the files that matter.

use super::bytes::{self, Kind, Odd};
use super::report::{NotChecked, Reason};
use super::settings::{self, Declared};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Read at most this much in all. The rest is reported as not checked.
const MAX_READ_BYTES: u64 = 32 * 1024 * 1024;
/// On top of that, search at most this many times as much of what's named as
/// an image, font, sound or video.
const MEDIA_SHARE: u64 = 2;
/// List at most this many files. A folder with more is reported.
const MAX_FILES: usize = 50_000;
/// Count at most this many more.
const MAX_COUNTED: usize = 1_000_000;
/// How much of each file is kept to tell what it is, read even past the limit.
const HEAD_BYTES: usize = 512;

/// One file.
pub(crate) struct TreeFile {
    /// Path from the checked folder, with `/` separators.
    pub path: String,
    /// The first bytes of the file.
    pub head: Vec<u8>,
    /// What it holds.
    pub kind: Kind,
    /// The file as text, when it is text (whatever its encoding).
    pub text: Option<String>,
    /// Other ways its bytes could be read as text, scanned too.
    pub also: Vec<String>,
    /// What's odd about how its text is written.
    pub odd: Option<Odd>,
    /// It's text, under the name of something else.
    pub mislabelled: bool,
    /// Only its start was read, as the limit was reached.
    pub cut: bool,
}

impl TreeFile {
    /// A file Check my setup read itself (`installed_scan.rs`), which says
    /// on its own what it didn't read: text as it is, or a program or other
    /// file that isn't text.
    pub(crate) fn installed(path: String, head: Vec<u8>, text: Option<String>) -> TreeFile {
        let kind = match &text {
            Some(_) => Kind::Text,
            None if bytes::is_program(&head) => Kind::Program,
            None => Kind::Media,
        };
        TreeFile {
            path,
            head,
            kind,
            text,
            also: Vec::new(),
            odd: None,
            mislabelled: false,
            cut: false,
        }
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn extension(&self) -> Option<String> {
        bytes::extension(self.name())
    }

    /// Why this file wasn't checked, if it wasn't.
    fn not_checked(&self) -> Option<Reason> {
        match self.kind {
            Kind::Program => Some(Reason::Program),
            Kind::PythonCache => Some(Reason::PythonCache),
            Kind::Archive => Some(Reason::Archive),
            Kind::Unknown => Some(Reason::Unknown),
            Kind::Media | Kind::Text | Kind::Document if self.cut => Some(Reason::OverLimit),
            Kind::Document => Some(Reason::Document),
            Kind::Media | Kind::Text => None,
        }
    }
}

/// The lines of `text`, numbered from 1. A lone carriage return ends a line
/// too, as it does for Markdown and some shells.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .flat_map(|(i, line)| line.split('\r').map(move |part| (i + 1, part)))
}

/// Every file in a folder, sorted by path.
pub(crate) struct Tree {
    pub files: Vec<TreeFile>,
    /// Files in the download that aren't in the folder: links, mostly.
    pub left_out: Vec<String>,
    /// Files past the limit on how many are listed. One of them is in
    /// [`Tree::not_checked`].
    pub unlisted: usize,
    /// What's in the folder but isn't a plain file that was read.
    others: Vec<NotChecked>,
    declared: OnceLock<Declared>,
}

impl Tree {
    /// A tree of files read elsewhere, sorted by path.
    pub(crate) fn new(files: Vec<TreeFile>) -> Tree {
        Tree {
            files,
            left_out: Vec::new(),
            unlisted: 0,
            others: Vec::new(),
            declared: OnceLock::new(),
        }
    }

    /// Reads the files in `root`. Links are followed only to files inside
    /// it; nothing outside it is read.
    pub fn read(root: &Path) -> io::Result<Tree> {
        Tree::read_within(root, MAX_READ_BYTES, MAX_FILES)
    }

    fn read_within(root: &Path, max_bytes: u64, max_files: usize) -> io::Result<Tree> {
        let mut others = Vec::new();
        let mut unlisted = 0;
        let mut found = list(root, max_files, &mut others, &mut unlisted)?;
        found.sort_by(|a, b| (a.size, &a.path).cmp(&(b.size, &b.path)));
        let (mut left_to_read, mut left_to_search) = (max_bytes, max_bytes * MEDIA_SHARE);
        let mut files = Vec::with_capacity(found.len());
        for entry in found {
            let left = if entry.media {
                &mut left_to_search
            } else {
                &mut left_to_read
            };
            let wanted = entry.size.min(*left);
            let cut = wanted < entry.size;
            let mut contents = Vec::new();
            fs::File::open(&entry.at)?
                .take(wanted.max(HEAD_BYTES as u64))
                .read_to_end(&mut contents)?;
            if entry.path.starts_with(".git/") && bytes::is_git_data(&entry.path, &contents) {
                continue;
            }
            *left -= wanted;
            files.push(read_file(entry.path, &contents, cut));
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        mark_python_caches(&mut files);
        Ok(Tree {
            files,
            left_out: Vec::new(),
            unlisted,
            others,
            declared: OnceLock::new(),
        })
    }

    /// What the settings files in the folder declare, read once.
    pub fn declared(&self) -> &Declared {
        self.declared.get_or_init(|| settings::read(self))
    }

    /// Everything in the folder that wasn't checked, and why.
    pub fn not_checked(&self) -> Vec<NotChecked> {
        let mut out: Vec<NotChecked> = self
            .files
            .iter()
            .filter_map(|file| {
                Some(NotChecked {
                    file: file.path.clone(),
                    reason: file.not_checked()?,
                })
            })
            .chain(self.others.iter().cloned())
            .collect();
        out.sort_by(|a, b| a.file.cmp(&b.file));
        out
    }
}

fn read_file(path: String, contents: &[u8], cut: bool) -> TreeFile {
    let name = path.rsplit('/').next().unwrap_or(&path);
    let decoded = bytes::decode(name, contents, cut);
    TreeFile {
        head: contents[..contents.len().min(HEAD_BYTES)].to_vec(),
        kind: decoded.kind,
        text: decoded.text,
        also: decoded.also,
        odd: decoded.odd,
        mislabelled: decoded.mislabelled,
        cut,
        path,
    }
}

/// `__pycache__/run.cpython-312.pyc` beside `run.py` is Python's own cache,
/// when Python only uses it while `run.py` looks unchanged.
fn mark_python_caches(files: &mut [TreeFile]) {
    let caches: Vec<usize> = (0..files.len())
        .filter(|&i| {
            let file = &files[i];
            let Some((folder, name)) = file.path.rsplit_once('/') else {
                return false;
            };
            let parent = match folder.strip_suffix("__pycache__") {
                Some(parent) if parent.is_empty() || parent.ends_with('/') => parent,
                _ => return false,
            };
            let Some(stem) = name
                .strip_suffix(".pyc")
                .and_then(|n| n.split_once(".cpython-"))
            else {
                return false;
            };
            let source = format!("{parent}{}.py", stem.0);
            file.kind == Kind::Program
                && bytes::is_dated_python_cache(&file.head)
                && files
                    .binary_search_by(|f| f.path.as_str().cmp(&source))
                    .is_ok()
        })
        .collect();
    for i in caches {
        files[i].kind = Kind::PythonCache;
    }
}

/// A file to read.
struct Entry {
    path: String,
    at: PathBuf,
    size: u64,
    media: bool,
}

/// Every file in `root`, in `others` what else is in it, and how many files
/// more than `max_files` there are.
fn list(
    root: &Path,
    max_files: usize,
    others: &mut Vec<NotChecked>,
    unlisted: &mut usize,
) -> io::Result<Vec<Entry>> {
    let real_root = dunce::canonicalize(root)?;
    let mut out: Vec<Entry> = Vec::new();
    let mut folders = vec![(root.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push((entry.path(), path));
                continue;
            }
            if out.len() + others.len() >= max_files {
                // The first stands for the rest, which are only counted.
                if *unlisted == 0 && out.len() + others.len() == max_files {
                    others.push(NotChecked {
                        file: path,
                        reason: Reason::OverLimit,
                    });
                } else {
                    *unlisted += 1;
                    if *unlisted >= MAX_COUNTED {
                        return Ok(out);
                    }
                }
                continue;
            }
            let mut skip = |path: String, reason: Reason| {
                others.push(NotChecked { file: path, reason });
            };
            if kind.is_file() {
                out.push(Entry {
                    media: bytes::is_media_name(&path),
                    size: entry.metadata()?.len(),
                    at: entry.path(),
                    path,
                });
            } else if kind.is_symlink() {
                match dunce::canonicalize(entry.path()) {
                    // A file in this folder, under another name.
                    Ok(real) if real.starts_with(&real_root) && real.is_file() => out.push(Entry {
                        media: bytes::is_media_name(&path),
                        size: real.metadata()?.len(),
                        at: real,
                        path,
                    }),
                    // A folder in this folder: its files are read anyway.
                    Ok(real) if real.starts_with(&real_root) && real.is_dir() => {}
                    _ => skip(path, Reason::Link),
                }
            } else {
                skip(path, Reason::Special);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reasons(tree: &Tree) -> Vec<(String, Reason)> {
        tree.not_checked()
            .into_iter()
            .map(|n| (n.file, n.reason))
            .collect()
    }

    #[test]
    fn a_folder_with_too_many_files_says_so() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..5 {
            fs::write(dir.path().join(format!("{n}.txt")), "x").unwrap();
        }

        let tree = Tree::read_within(dir.path(), 1000, 3).unwrap();

        assert_eq!(tree.files.len(), 3);
        assert_eq!((reasons(&tree).len(), tree.unlisted), (1, 1));
        assert_eq!(reasons(&tree)[0].1, Reason::OverLimit);
    }

    #[test]
    fn past_the_limit_the_smallest_files_are_read_and_the_rest_reported() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "x".repeat(4000)).unwrap();
        let png = [&b"\x89PNG\r\n\x1a\n\0"[..], &[0xFF; 10_000]].concat();
        fs::write(dir.path().join("b.png"), png).unwrap();
        fs::write(dir.path().join("c.sh"), "echo hi\n").unwrap();
        fs::write(dir.path().join("d.txt"), "x".repeat(5000)).unwrap();

        let tree = Tree::read_within(dir.path(), 4500, 100).unwrap();

        assert_eq!(
            reasons(&tree),
            [
                ("b.png".to_owned(), Reason::OverLimit),
                ("d.txt".to_owned(), Reason::OverLimit)
            ]
        );
        let text = |i: usize| tree.files[i].text.as_deref().map(str::len);
        assert_eq!(
            (text(0), text(2), text(3)),
            (Some(4000), Some(8), Some(512))
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_are_read_inside_the_folder_and_reported_outside_it() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret"), "private").unwrap();
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/data.txt"), "echo hi\n").unwrap();
        symlink("sub/data.txt", dir.path().join("run.sh")).unwrap();
        symlink("sub", dir.path().join("again")).unwrap();
        symlink("../..", dir.path().join("sub/up")).unwrap();
        symlink(outside.path().join("secret"), dir.path().join("out.sh")).unwrap();
        symlink("gone", dir.path().join("broken")).unwrap();

        let tree = Tree::read(dir.path()).unwrap();

        let files: Vec<(&str, Option<&str>)> = tree
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.text.as_deref()))
            .collect();
        assert_eq!(
            files,
            [
                ("run.sh", Some("echo hi\n")),
                ("sub/data.txt", Some("echo hi\n"))
            ]
        );
        assert_eq!(
            reasons(&tree),
            [
                ("broken".to_owned(), Reason::Link),
                ("out.sh".to_owned(), Reason::Link),
                ("sub/up".to_owned(), Reason::Link),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_is_not_a_plain_file_is_never_opened() {
        let dir = tempfile::tempdir().unwrap();
        // Opening a socket or named pipe could wait for ever.
        let _socket = std::os::unix::net::UnixListener::bind(dir.path().join("s")).unwrap();

        let tree = Tree::read(dir.path()).unwrap();

        assert_eq!(reasons(&tree), [("s".to_owned(), Reason::Special)]);
    }

    #[test]
    fn an_installed_copys_git_folder_is_read_except_gits_own_data() {
        let dir = tempfile::tempdir().unwrap();
        for (path, bytes) in [
            (".git/hooks/run.sh", &b"#!/bin/sh\necho hi\n"[..]),
            (".git/objects/ab/cdef", b"\x78\x01\xff\0"),
            (".git/objects/pack/pack-1.pack", b"PACK\0\0\0\x02\xff"),
            (".git/objects/run.sh", b"#!/bin/sh\n"),
            (".git/index", b"DIRC\0\0\0\x02"),
            ("SKILL.md", b"---\nname: x\n---\n"),
        ] {
            let at = dir.path().join(path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, bytes).unwrap();
        }

        let tree = Tree::read(dir.path()).unwrap();

        let files: Vec<&str> = tree.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            files,
            [".git/hooks/run.sh", ".git/objects/run.sh", "SKILL.md"]
        );
        assert_eq!(reasons(&tree), []);
    }
}
