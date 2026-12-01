//! Reading files iskillo doesn't control: what a Plugin ships, and the
//! settings of a Project someone else wrote. Only regular files, up to a
//! size, and a reason never quotes what's in the file (it may hold keys).

use super::inside;
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

/// The most read of one file. Settings and manifests are far smaller.
const MOST: u64 = 4 * 1024 * 1024;

/// A text file's contents: `Ok(None)` when it doesn't exist, `Err` with the
/// reason when it isn't a regular file, is too large or isn't text. A link
/// counts as the file it leads to; devices and pipes are never opened.
pub(crate) fn text(path: &Path) -> Result<Option<String>, String> {
    let about = match fs::metadata(path) {
        Ok(about) => about,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !about.is_file() {
        return Err("it isn't a regular file".to_owned());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MOST {
        return Err("it's too large".to_owned());
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "it isn't UTF-8 text".to_owned())
}

/// A JSON file's contents, like [`text`].
pub(crate) fn json(path: &Path) -> Result<Option<Value>, String> {
    let Some(text) = text(path)? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("it isn't valid JSON (line {})", e.line()))
}

/// A JSON file inside the Plugin in `root`, like [`json`]. One that leads out
/// of the Plugin doesn't exist: no Harness loads it.
pub(crate) fn json_in(root: &Path, path: &Path) -> Result<Option<Value>, String> {
    if !inside(root, path) {
        return Ok(None);
    }
    json(path)
}

/// Whether `folder`, in the Plugin in `root`, is a Skill iskillo may read.
pub(crate) fn is_skill(root: &Path, folder: &Path) -> bool {
    let file = folder.join("SKILL.md");
    inside(root, &file) && fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MOST)
}
