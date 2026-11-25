//! Claude Code's Global Skills: what `~/.claude/skills` holds, which installer
//! put each one there, and whether `skillOverrides` turns it off.

use super::folder::{self, Read};
use super::{Found, HarnessEntry, Item, ItemKind, Paths, Placement, Problem, Source, State};
use crate::detect::{description, join};
use crate::library::{self, SkillLock};
use crate::{Harness, ShownPath};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::ClaudeCode;

/// Orchestra's store, relative to the home: `<category>/<skill>` folders, or
/// `<skill>` for its standalone Skills.
const ORCHESTRA: &str = ".orchestra/skills";

/// Claude Code's Plugin install records.
const INSTALLED_PLUGINS: &str = ".claude/plugins/installed_plugins.json";

pub(crate) fn global_skills(paths: &Paths<'_>, problems: &mut Vec<Problem>) -> Vec<Found> {
    // Shown paths are measured from the canonical home, the form links resolve to.
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let home = home.as_path();
    let description = description(HARNESS);
    let settings = Settings::read(home, description.skill_switches, problems);
    let lock = read_lock(home, paths, problems);
    let stores = Stores::in_home(home);

    let mut found = Vec::new();
    for rel in description.skill_folders {
        for read in folder::read(&join(home, rel)) {
            match read {
                Read::Skill(entry) => {
                    found.push(from_folder(home, &stores, lock.as_ref(), &settings, entry))
                }
                Read::Dangling { link, target } => problems.push(Problem::DanglingLink {
                    harness: HARNESS,
                    link: folder::shown(home, &link),
                    target,
                }),
            }
        }
    }
    found.extend(plugin_skills(home, &settings, problems));
    found
}

/// Where other installers keep the Skills they link into a Harness's folder.
pub(super) struct Stores {
    library: Option<PathBuf>,
    orchestra: Option<PathBuf>,
}

impl Stores {
    pub(super) fn in_home(home: &Path) -> Stores {
        Stores {
            library: folder::canonical(&join(home, library::FOLDER)).ok(),
            orchestra: folder::canonical(&join(home, ORCHESTRA)).ok(),
        }
    }
}

/// A found Skill's group id, Source, place and Orchestra category.
pub(super) type SourceOf = (String, Source, Option<ShownPath>, Option<String>);

fn from_folder(
    home: &Path,
    stores: &Stores,
    lock: Option<&SkillLock>,
    settings: &Settings,
    entry: folder::Entry,
) -> Found {
    let (group_id, source, place, category) = store_source(home, stores, lock, &entry)
        .unwrap_or_else(|| {
            let place = entry
                .seen_at
                .parent()
                .map(|parent| folder::shown(home, parent));
            ("folder".to_owned(), Source::Folder, place, None)
        });
    from_parts(home, settings, entry, (group_id, source, place, category))
}

/// The Source of a Skill whose files are in the Library (named by the lock)
/// or in Orchestra's store; `None` for any other folder.
pub(super) fn store_source(
    home: &Path,
    stores: &Stores,
    lock: Option<&SkillLock>,
    entry: &folder::Entry,
) -> Option<SourceOf> {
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
        Some(match lock.and_then(|lock| lock.entry(&library_name)) {
            Some(record) => (
                format!("npx-skills:{}", record.source),
                Source::NpxSkills {
                    repository: record.source,
                    url: record.source_url,
                },
                place,
                None,
            ),
            None => ("library".to_owned(), Source::Library, place, None),
        })
    } else if let Some((store, rel)) = inside(&stores.orchestra) {
        // `<category>/<skill>`; a standalone Skill has no category folder.
        let category = (rel.components().count() > 1)
            .then(|| first_component(&rel))
            .flatten();
        Some((
            "orchestra".to_owned(),
            Source::Orchestra,
            Some(folder::shown(home, &store)),
            category,
        ))
    } else {
        None
    }
}

fn from_parts(
    home: &Path,
    settings: &Settings,
    entry: folder::Entry,
    (group_id, source, place, category): SourceOf,
) -> Found {
    let name = entry
        .skill
        .name
        .clone()
        .unwrap_or_else(|| entry.folder_name.clone());
    // Claude Code keys `skillOverrides` by the Skill's own name, which can
    // differ from its folder's (Orchestra's `awq` folder is `awq-quantization`).
    let state = settings.skill_state(&[name.as_str(), entry.folder_name.as_str()]);
    let placement = if entry.linked {
        Placement::Linked
    } else {
        Placement::OwnFolder
    };
    Found {
        item: Item {
            id: format!("{group_id}/{}", entry.folder_name),
            kind: ItemKind::Skill,
            name,
            description: entry.skill.description,
            category,
            folder: folder::shown(home, &entry.resolved),
            harnesses: vec![HarnessEntry {
                harness: HARNESS,
                state,
                placement,
                seen_at: vec![folder::shown(home, &entry.seen_at)],
            }],
            unseen: Vec::new(),
        },
        group_id,
        source,
        place,
    }
}

/// Skills that come with a Plugin installed for the user (Global scope). They
/// follow the Plugin's own switch (`enabledPlugins`), so they're managed
/// elsewhere.
fn plugin_skills(home: &Path, settings: &Settings, problems: &mut Vec<Problem>) -> Vec<Found> {
    let file = join(home, INSTALLED_PLUGINS);
    let records = match folder::read_json(&file) {
        Ok(Some(records)) => records,
        Ok(None) => return Vec::new(),
        Err(reason) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            });
            return Vec::new();
        }
    };
    let Some(plugins) = records.get("plugins").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, installs) in plugins {
        let (plugin, marketplace) = key.split_once('@').unwrap_or((key.as_str(), ""));
        let user_install = installs
            .as_array()
            .into_iter()
            .flatten()
            .find(|install| install.get("scope").and_then(Value::as_str) == Some("user"));
        let Some(install_path) = user_install
            .and_then(|install| install.get("installPath"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let install_path = PathBuf::from(install_path);
        let group_id = format!("plugin:{key}");
        let plugin_on = settings.plugin_enabled(key);
        for skill_folder in skill_folders_in(&install_path.join("skills")) {
            let Some(skill) = folder::skill_md(&skill_folder) else {
                continue;
            };
            let folder_name = file_name(&skill_folder);
            let name = skill.name.unwrap_or_else(|| folder_name.clone());
            let state = if plugin_on {
                settings.skill_state(&[&format!("{plugin}:{name}")])
            } else {
                State::Off
            };
            found.push(Found {
                group_id: group_id.clone(),
                source: Source::Plugin {
                    plugin: plugin.to_owned(),
                    marketplace: marketplace.to_owned(),
                },
                place: Some(folder::shown(home, &install_path)),
                item: Item {
                    id: format!("{group_id}/{folder_name}"),
                    kind: ItemKind::Skill,
                    name,
                    description: skill.description,
                    category: None,
                    folder: folder::shown(home, &skill_folder),
                    harnesses: vec![HarnessEntry {
                        harness: HARNESS,
                        state,
                        placement: Placement::ManagedElsewhere,
                        seen_at: vec![folder::shown(home, &skill_folder)],
                    }],
                    unseen: Vec::new(),
                },
            });
        }
    }
    found
}

fn skill_folders_in(folder: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn first_component(rel: &Path) -> Option<String> {
    rel.components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
}

/// The `npx skills` lock, read without changing it. A missing lock is no
/// lock; an unreadable one is reported.
pub(super) fn read_lock(
    home: &Path,
    paths: &Paths<'_>,
    problems: &mut Vec<Problem>,
) -> Option<SkillLock> {
    let file = library::lock_path(home, paths.xdg_state_home);
    let text = match fs::read_to_string(&file) {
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

/// The parts of `~/.claude/settings.json` the inventory reads.
#[derive(Default)]
struct Settings {
    skill_overrides: serde_json::Map<String, Value>,
    enabled_plugins: serde_json::Map<String, Value>,
}

impl Settings {
    fn read(home: &Path, rel: &str, problems: &mut Vec<Problem>) -> Settings {
        let file = join(home, rel);
        let json = match folder::read_json(&file) {
            Ok(json) => json.unwrap_or(Value::Null),
            Err(reason) => {
                problems.push(Problem::UnreadableFile {
                    file: folder::shown(home, &file),
                    reason,
                });
                Value::Null
            }
        };
        let object = |key: &str| {
            json.get(key)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        };
        Settings {
            skill_overrides: object("skillOverrides"),
            enabled_plugins: object("enabledPlugins"),
        }
    }

    /// Off when `skillOverrides` says "off" under the first of `keys` it has;
    /// on otherwise.
    fn skill_state(&self, keys: &[&str]) -> State {
        let value = keys
            .iter()
            .find_map(|key| self.skill_overrides.get(*key))
            .and_then(Value::as_str);
        if value == Some("off") {
            State::Off
        } else {
            State::On
        }
    }

    /// A Plugin is on unless `enabledPlugins` says `false`.
    fn plugin_enabled(&self, key: &str) -> bool {
        self.enabled_plugins.get(key).and_then(Value::as_bool) != Some(false)
    }
}
