//! Which Source a Skill folder came from, whichever Harness found it: the
//! Library (with the `npx skills` lock saying from where), Orchestra's store,
//! or a folder the user put there. Every Harness adapter groups its Skills
//! the same way, so one Item shows once with a column per Harness.

use super::folder::{self, Entry};
use super::{Problem, Source};
use crate::ShownPath;
use crate::detect::join;
use crate::library::{self, SkillLock};
use crate::mcp::mask::without_credentials;
use std::path::{Path, PathBuf};

/// Orchestra's store, relative to the home: `<category>/<skill>` folders, or
/// `<skill>` for its standalone Skills.
const ORCHESTRA: &str = ".orchestra/skills";

/// Where other installers keep the Skills they link into Harness folders.
pub(crate) struct Stores {
    pub(crate) library: Option<PathBuf>,
    orchestra: Option<PathBuf>,
}

impl Stores {
    pub(crate) fn in_home(home: &Path) -> Stores {
        Stores {
            library: folder::canonical(&join(home, library::FOLDER)).ok(),
            orchestra: folder::canonical(&join(home, ORCHESTRA)).ok(),
        }
    }
}

/// Where one Skill folder came from.
pub(crate) struct Origin {
    pub(crate) group_id: String,
    pub(crate) source: Source,
    /// The folder the group's files live in.
    pub(crate) place: Option<ShownPath>,
    /// Orchestra's category folder.
    pub(crate) category: Option<String>,
}

/// The Source of the Skill `entry` resolves to.
pub(crate) fn origin(
    home: &Path,
    stores: &Stores,
    lock: Option<&SkillLock>,
    entry: &Entry,
) -> Origin {
    let inside = |store: &Option<PathBuf>| {
        store.as_ref().and_then(|store| {
            entry
                .resolved
                .strip_prefix(store)
                .ok()
                .map(|rel| (store.clone(), rel.to_path_buf()))
        })
    };
    if let Some((store, rel)) = inside(&stores.library) {
        let library_name = first_component(&rel).unwrap_or_else(|| entry.folder_name.clone());
        let place = Some(folder::shown(home, &store));
        return match lock.and_then(|lock| lock.entry(&library_name)) {
            // The lock keeps addresses as given, credentials included: never
            // shown (#79), and so never in an id either.
            Some(record) => Origin {
                group_id: format!("npx-skills:{}", without_credentials(&record.source)),
                source: Source::NpxSkills {
                    repository: without_credentials(&record.source),
                    url: record.source_url.as_deref().map(without_credentials),
                },
                place,
                category: None,
            },
            None => Origin {
                group_id: "library".to_owned(),
                source: Source::Library,
                place,
                category: None,
            },
        };
    }
    if let Some((store, rel)) = inside(&stores.orchestra) {
        // `<category>/<skill>`; a standalone Skill has no category folder.
        let category = (rel.components().count() > 1)
            .then(|| first_component(&rel))
            .flatten();
        return Origin {
            group_id: "orchestra".to_owned(),
            source: Source::Orchestra,
            place: Some(folder::shown(home, &store)),
            category,
        };
    }
    Origin {
        group_id: "folder".to_owned(),
        source: Source::Folder,
        place: entry
            .seen_at
            .parent()
            .map(|parent| folder::shown(home, parent)),
        category: None,
    }
}

pub(crate) fn first_component(rel: &Path) -> Option<String> {
    rel.components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
}

/// The `npx skills` lock, read without changing it. A missing lock is no
/// lock; an unreadable one is reported.
pub(crate) fn read_lock(
    home: &Path,
    xdg_state_home: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Option<SkillLock> {
    let file = library::lock_path(home, xdg_state_home);
    let text = match crate::read::settings(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason: e.to_string(),
            });
            return None;
        }
    };
    match SkillLock::parse(&text) {
        Ok(lock) => Some(lock),
        Err(e) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason: e.to_string(),
            });
            None
        }
    }
}
