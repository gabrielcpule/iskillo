//! The fetched files, read once, as data.

use std::fs;
use std::path::Path;

/// Files bigger than this are listed but not read or scanned.
const MAX_SCANNED_BYTES: u64 = 1024 * 1024;

/// One fetched file.
pub(crate) struct TreeFile {
    /// Path from the checked folder, with `/` separators.
    pub path: String,
    /// The first bytes of the file (all of it if small enough).
    pub head: Vec<u8>,
    /// The whole file as text, when it is small, UTF-8 and has no NUL bytes.
    pub text: Option<String>,
}

impl TreeFile {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn extension(&self) -> Option<String> {
        let name = self.name();
        name.rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map(|(_, ext)| ext.to_ascii_lowercase())
    }

    pub fn lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.text
            .as_deref()
            .unwrap_or_default()
            .lines()
            .enumerate()
            .map(|(i, line)| (i + 1, line))
    }
}

/// Every fetched file, sorted by path.
pub(crate) struct Tree {
    pub files: Vec<TreeFile>,
}

impl Tree {
    pub fn read(root: &Path) -> std::io::Result<Tree> {
        let mut files = Vec::new();
        walk(root, "", &mut files)?;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Tree { files })
    }

    pub fn get(&self, path: &str) -> Option<&TreeFile> {
        self.files.iter().find(|f| f.path == path)
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<TreeFile>) -> std::io::Result<()> {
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
            if path == ".git" {
                continue;
            }
            walk(&entry.path(), &path, out)?;
        } else if kind.is_file() {
            let size = entry.metadata()?.len();
            let bytes = if size <= MAX_SCANNED_BYTES {
                fs::read(entry.path())?
            } else {
                let mut head = vec![0; 8192];
                let mut file = fs::File::open(entry.path())?;
                let read = std::io::Read::read(&mut file, &mut head)?;
                head.truncate(read);
                head
            };
            let text = (size <= MAX_SCANNED_BYTES && !bytes.contains(&0))
                .then(|| String::from_utf8(bytes.clone()).ok())
                .flatten();
            let head_len = bytes.len().min(8192);
            let mut head = bytes;
            head.truncate(head_len);
            out.push(TreeFile { path, head, text });
        }
    }
    Ok(())
}
