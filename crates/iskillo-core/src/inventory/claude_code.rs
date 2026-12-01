//! Claude Code's Global Skills: what `~/.claude/skills` holds, which installer
//! put each one there, and whether `skillOverrides` turns it off.

use super::folder::{self, Read};
use super::sources::{self, Origin, Stores};
use super::{Found, HarnessEntry, Item, ItemKind, Paths, Placement, Problem, Source, State};
use crate::detect::{description, join};
use crate::library::SkillLock;
use crate::plugins::claude_code as plugins;
use crate::{Harness, Platform};
use serde_json::Value;
use std::path::Path;

const HARNESS: Harness = Harness::ClaudeCode;

pub(crate) use crate::plugins::claude_code::INSTALLED_PLUGINS;

/// Claude Code's Global Skills, plus in `project` the Skills of Plugins
/// installed only for it (its own Skills folder is read by [`super::project`]).
pub(crate) fn global_skills(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    // Shown paths are measured from the canonical home, the form links resolve to.
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let home = home.as_path();
    let description = description(HARNESS);
    let settings = Settings::read(paths, home, description.skill_switches, problems);
    let lock = sources::read_lock(home, paths.xdg_state_home, problems);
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
    found.extend(plugin_skills(
        home,
        paths.claude_code_system,
        project,
        &settings,
        problems,
    ));
    found
}

fn from_folder(
    home: &Path,
    stores: &Stores,
    lock: Option<&SkillLock>,
    settings: &Settings,
    entry: folder::Entry,
) -> Found {
    let Origin {
        group_id,
        source,
        place,
        category,
    } = sources::origin(home, stores, lock, &entry);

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
                project: None,
            }],
            unseen: Vec::new(),
        },
        group_id,
        source,
        place,
    }
}

/// Skills that come with a Plugin installed for the user, or in a Project
/// for that Project. They follow the Plugin's own switch (`enabledPlugins`,
/// in a Project the highest settings file that has it), so they're managed
/// elsewhere. A Plugin's Skills are wherever its manifest puts them, nested
/// folders included (see [`plugins::skill_folders`]).
fn plugin_skills(
    home: &Path,
    system: &Path,
    project: Option<&Path>,
    settings: &Settings,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let records = plugins::applying(plugins::records(home, problems), project);
    if records.is_empty() {
        return Vec::new();
    }
    // Problems with these files are reported by the Skills settings read.
    let at = plugins::Where {
        home,
        system,
        project,
        platform: Platform::current(),
    };
    let layers = plugins::Layers::read(&at, &mut Vec::new());
    let mut found = Vec::new();
    for record in records {
        let key = record.key.as_str();
        let (plugin, marketplace) = key.split_once('@').unwrap_or((key, ""));
        let install_path = record.install_path.clone();
        let manifest = plugins::manifest(&install_path);
        let plugin_on = layers.state(key).0 == State::On;
        let group_id = format!("plugin:{key}");
        for skill_folder in plugins::skill_folders(&install_path, &manifest) {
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
                        project: None,
                    }],
                    unseen: Vec::new(),
                },
            });
        }
    }
    found
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The parts of `~/.claude/settings.json` the inventory reads.
#[derive(Default)]
struct Settings {
    skill_overrides: serde_json::Map<String, Value>,
}

impl Settings {
    fn read(paths: &Paths<'_>, home: &Path, rel: &str, problems: &mut Vec<Problem>) -> Settings {
        let file = join(home, rel);
        let json = match paths.json(&file) {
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
}
