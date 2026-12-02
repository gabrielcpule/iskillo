//! Looking inside a checked copy, read-only, for "View all files". Only
//! paths inside the copy can be read; nothing in it is ever run.

use super::{CheckedCopy, shown};
use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Files bigger than this are listed but not shown.
const MAX_SHOWN_BYTES: u64 = 1024 * 1024;

/// One file from a checked copy, as "View all files" shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FileContents {
    /// A UTF-8 text file, with characters that can't be seen made visible.
    Text { text: String },
    /// A compiled program or other file that isn't text.
    Binary { bytes: u64 },
    /// Text too big to show.
    TooLarge { bytes: u64 },
}

/// Why a file couldn't be read from a checked copy.
#[derive(Debug, thiserror::Error)]
pub enum ReadFileError {
    /// The path is absolute, has `..`, `.`, `\` or a drive, or is empty: it
    /// could point outside the copy, so it isn't followed at all.
    #[error("{0:?} isn't a path inside the checked files")]
    OutsideCopy(String),
    #[error("there's no file {0} in the checked files")]
    NotFound(String),
    #[error("couldn't read {path}: {reason}")]
    Io { path: String, reason: String },
}

impl CheckedCopy {
    /// Every file in the copy, from its folder with `/` separators, sorted.
    pub fn files(&self) -> io::Result<Vec<String>> {
        let mut files = Vec::new();
        walk(self.path(), "", &mut files)?;
        files.sort();
        Ok(files)
    }

    /// Reads the file at `path` (as [`files`](Self::files) lists it). Refuses
    /// anything that isn't a plain relative path inside the copy.
    pub fn read_file(&self, path: &str) -> Result<FileContents, ReadFileError> {
        let target = self.resolve(path)?;
        let io_error = |e: io::Error| ReadFileError::Io {
            path: path.to_string(),
            reason: e.to_string(),
        };
        let metadata = match fs::symlink_metadata(&target) {
            Ok(m) if m.is_file() => m,
            Ok(_) => return Err(ReadFileError::NotFound(path.to_string())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(ReadFileError::NotFound(path.to_string()));
            }
            Err(e) => return Err(io_error(e)),
        };
        let bytes = metadata.len();
        if bytes > MAX_SHOWN_BYTES {
            let mut head = [0u8; 8192];
            let read = io::Read::read(&mut fs::File::open(&target).map_err(io_error)?, &mut head)
                .map_err(io_error)?;
            let head = &head[..read];
            return Ok(if head.contains(&0) || std::str::from_utf8(head).is_err() {
                FileContents::Binary { bytes }
            } else {
                FileContents::TooLarge { bytes }
            });
        }
        let contents = fs::read(&target).map_err(io_error)?;
        if contents.contains(&0) {
            return Ok(FileContents::Binary { bytes });
        }
        match String::from_utf8(contents) {
            Ok(text) => Ok(FileContents::Text {
                text: shown::visible(text),
            }),
            Err(_) => Ok(FileContents::Binary { bytes }),
        }
    }

    /// The file `path` names inside the copy, after checking every part of
    /// it is a plain name, and that the result is still inside the copy.
    fn resolve(&self, path: &str) -> Result<PathBuf, ReadFileError> {
        let outside = || ReadFileError::OutsideCopy(path.to_string());
        if path.is_empty() || path.contains(['\\', ':', '\0']) {
            return Err(outside());
        }
        let parts: Vec<&str> = path.split('/').collect();
        if parts
            .iter()
            .any(|p| p.is_empty() || *p == "." || *p == "..")
        {
            return Err(outside());
        }
        let target = parts
            .iter()
            .fold(self.path().to_path_buf(), |p, part| p.join(part));
        // Belt and braces: the copy holds no links, but if something did
        // point elsewhere, refuse to follow it.
        if let (Ok(root), Ok(real)) = (self.path().canonicalize(), target.canonicalize())
            && !real.starts_with(&root)
        {
            return Err(outside());
        }
        Ok(target)
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), &path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}
