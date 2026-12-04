//! Reading files iskillo doesn't control: what a Plugin ships, and the
//! settings of a Project someone else wrote, through [`crate::read`]. Only
//! regular files, up to a size, and a reason never quotes what's in the file
//! (it may hold keys).

use super::inside;
use crate::read::{self as door, Fence};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// A settings file's contents: `Ok(None)` when it doesn't exist, `Err` with
/// the reason when it isn't a regular file, is too large or isn't text. A
/// link counts as the file it leads to; devices and pipes are never opened.
pub(crate) fn text(path: &Path) -> Result<Option<String>, String> {
    text_in(&Fence::none(), path)
}

/// [`text`], refused when `path` is a file of the Project in `fence` that
/// leads outside it.
pub(crate) fn text_in(fence: &Fence, path: &Path) -> Result<Option<String>, String> {
    fence
        .text(path, door::settings_limit(path))
        .map_err(|refused| refused.to_string())
}

/// A file a Plugin ships (its code, a manifest), like [`text`] with the
/// larger limit those have.
pub(crate) fn shipped(path: &Path) -> Result<Option<String>, String> {
    door::text(path, door::PLUGIN).map_err(|refused| refused.to_string())
}

/// A JSON settings file's contents, like [`text`].
pub(crate) fn json(path: &Path) -> Result<Option<Value>, String> {
    json_of(text(path)?)
}

/// [`json`], like [`text_in`].
pub(crate) fn json_fenced(fence: &Fence, path: &Path) -> Result<Option<Value>, String> {
    json_of(text_in(fence, path)?)
}

fn json_of(text: Option<String>) -> Result<Option<Value>, String> {
    let Some(text) = text else {
        return Ok(None);
    };
    crate::parse::json(&text).map(Some).map_err(String::from)
}

/// A JSON file inside the Plugin in `root`, like [`shipped`]. One that leads
/// out of the Plugin doesn't exist: no Harness loads it.
pub(crate) fn json_in(root: &Path, path: &Path) -> Result<Option<Value>, String> {
    if !inside(root, path) {
        return Ok(None);
    }
    json_of(shipped(path)?)
}

/// Whether `folder`, in the Plugin in `root`, is a Skill iskillo may read.
pub(crate) fn is_skill(root: &Path, folder: &Path) -> bool {
    let file = folder.join("SKILL.md");
    inside(root, &file)
        && fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= door::SETTINGS)
}
