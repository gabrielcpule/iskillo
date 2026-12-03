//! Reading a Skills folder as a Harness sees it: plain folders, links and
//! junctions, each followed to where the files really are.
//!
//! Links aren't assumed to be relative: `npx skills` writes relative symlinks
//! on Unix but absolute junctions on Windows, and Orchestra writes absolute
//! links everywhere. Every entry is resolved by the OS and compared as a
//! canonical path, so all of these land in the same place.

use super::Problem;
use crate::ShownPath;
use crate::detect::shown_from_home;
use crate::read::{self, Fence, Refused};
use crate::safety::inventory::frontmatter;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// One entry of a Skills folder that holds a Skill.
pub(crate) struct Entry {
    /// The entry's own name in the folder.
    pub(crate) folder_name: String,
    /// The path the Harness sees it through.
    pub(crate) seen_at: PathBuf,
    /// Where the files really are (canonical).
    pub(crate) resolved: PathBuf,
    /// Whether `seen_at` is a link or junction rather than a plain folder.
    pub(crate) linked: bool,
    pub(crate) skill: SkillMd,
}

/// What a folder's entries came to.
pub(crate) enum Read {
    Skill(Entry),
    /// A link whose folder is gone, with the target as written.
    Dangling {
        link: PathBuf,
        target: String,
    },
    /// A `SKILL.md` that isn't read (see [`crate::read`]), and why.
    Unreadable {
        file: PathBuf,
        reason: String,
    },
}

/// The `SKILL.md` fields the inventory shows.
pub(crate) struct SkillMd {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}

/// The Skills in `folder`, sorted by entry name. Entries that aren't folders
/// with a `SKILL.md` are skipped; links to folders that are gone, and a
/// `SKILL.md` that can't be read, are reported.
pub(crate) fn read(folder: &Path) -> Vec<Read> {
    read_in(folder, &Fence::none())
}

/// [`read`] for a Skills folder in a Project: a `SKILL.md` that is a link
/// leading outside `fence` isn't read. A Skill's folder may be a link from
/// anywhere: the Harness loads it, so it's listed.
pub(crate) fn read_in(folder: &Path, fence: &Fence) -> Vec<Read> {
    let Ok(canonical_folder) = canonical(folder) else {
        return Vec::new();
    };
    let Ok(listing) = fs::read_dir(&canonical_folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = listing
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| {
            let seen_at = canonical_folder.join(&name);
            let resolved = match canonical(&seen_at) {
                Ok(resolved) => resolved,
                Err(_) => {
                    let target = fs::read_link(&seen_at)
                        .map(|t| t.display().to_string())
                        .unwrap_or_default();
                    return Some(Read::Dangling {
                        link: seen_at,
                        target,
                    });
                }
            };
            if !resolved.is_dir() {
                // A plain file (a README, say) is no Skill.
                return None;
            }
            let skill = match skill_md_in(&resolved, fence) {
                Ok(skill) => skill?,
                Err(refused) => {
                    return Some(Read::Unreadable {
                        file: resolved.join(SKILL_MD),
                        reason: refused.to_string(),
                    });
                }
            };
            Some(Read::Skill(Entry {
                folder_name: name,
                linked: resolved != seen_at,
                seen_at,
                resolved,
                skill,
            }))
        })
        .collect()
}

const SKILL_MD: &str = "SKILL.md";

/// The `SKILL.md` in `folder`, when `folder` is a Skill whose `SKILL.md` can
/// be read.
pub(crate) fn skill_md(folder: &Path) -> Option<SkillMd> {
    skill_md_in(folder, &Fence::none()).ok().flatten()
}

/// The `SKILL.md` in `folder`: `Ok(None)` when there's none, refused when
/// it isn't a regular file, is too large or leads outside `fence`.
pub(crate) fn skill_md_in(folder: &Path, fence: &Fence) -> Result<Option<SkillMd>, Refused> {
    let file = folder.join(SKILL_MD);
    let Some(text) = fence.text(&file, read::SETTINGS)? else {
        return Ok(None);
    };
    Ok(Some(fields_of(&text)))
}

fn fields_of(text: &str) -> SkillMd {
    let fields = frontmatter(text);
    let field = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            // A YAML block (`description: >`) isn't read line by line here.
            .filter(|v| !v.is_empty() && !v.starts_with(['>', '|']))
    };
    SkillMd {
        name: field("name"),
        description: field("description"),
    }
}

/// Reports `file` as unreadable for `reason`, once.
pub(crate) fn report_unreadable(
    home: &Path,
    file: &Path,
    reason: String,
    problems: &mut Vec<Problem>,
) {
    let file = shown(home, file);
    let known = problems
        .iter()
        .any(|p| matches!(p, Problem::UnreadableFile { file: f, .. } if *f == file));
    if !known {
        problems.push(Problem::UnreadableFile { file, reason });
    }
}

/// The canonical form of `path`, without Windows' `\\?\` prefix, so paths
/// compare equal however they were reached.
pub(crate) fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// `path` with the short form shown to people, relative to `home`.
pub(crate) fn shown(home: &Path, path: &Path) -> ShownPath {
    ShownPath {
        path: path.to_path_buf(),
        shown: shown_from_home(home, path),
    }
}

/// A JSON file's contents, from reading its `text`: `Ok(None)` when it doesn't
/// exist, `Err` with the reason when it isn't valid JSON.
pub(crate) fn json_of(text: std::io::Result<String>) -> Result<Option<Value>, String> {
    match text {
        Ok(text) => crate::parse::json(&text).map(Some).map_err(String::from),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
