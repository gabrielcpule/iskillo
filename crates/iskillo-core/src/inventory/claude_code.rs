//! Claude Code's Global Skills: what `~/.claude/skills` holds, which installer
//! put each one there, and whether `skillOverrides` turns it off.
//!
//! # Which `skillOverrides` key Claude Code honours
//!
//! Read in Claude Code 2.1.332's own program (`/opt/claude-code/bin/claude`,
//! the bundled JavaScript; minified names as they are in that build), without
//! running it, on 2026-12-01, and again in 2.1.333 (its package version) on
//! 2026-12-02, where the same holds:
//!
//! - The Skills folder loader reads each entry of `~/.claude/skills` and of a
//!   Project's `.claude/skills` and builds the Skill with
//!   `Sbs({..., skillName: _e.name, ...})`, `_e` being the folder entry (a
//!   link counts as an entry, under its own name). `yzt` then sets the
//!   Skill's `name` to that `skillName`; SKILL.md's `name` becomes only
//!   `displayName` (`BQe`: `displayName: Lyn(e.name, ...)`), which
//!   `userFacingName()` returns for the `/` menu.
//! - Every lookup of a Skill's state goes through `A$e` → `w` → `W` → `K`,
//!   which tries `[e.name, ...rRr(e)]` in the merged settings (user, then
//!   Project shared, then Project local, then flags and policy, the later
//!   winning) with `Object.hasOwn`: exact and case-sensitive. `rRr` adds
//!   `unqualifiedName` only for Skills synced from claude.ai and for nested
//!   `<subdir>/.claude/skills` Skills (named `<subdir>:<folder>`, see `YXs`).
//!   `displayName` is never looked up.
//! - Claude Code's own `/skills` menu writes `{[cmdName]: state}` to
//!   `.claude/settings.local.json` (`nd`), with `cmdName: bt.name`: the
//!   folder name again.
//! - A Plugin's Skills (`source === "plugin"`) go through `VKt` and `ae`,
//!   whose keys (`j`) are empty unless the Plugin is Anthropic's converted
//!   `anthropic-skills` one: `skillOverrides` never reaches another Plugin's
//!   Skills. Its docs agree: "Plugin skills are not affected by
//!   `skillOverrides`. Manage those through `/plugin` instead."
//! - Only `"off"` hides a Skill from both Claude and the `/` menu; `"on"`,
//!   `"name-only"` and `"user-invocable-only"` keep it loadable.
//! - Each SKILL.md loads once (2.1.333): the loader puts the organization's
//!   Skills first, then `~/.claude/skills`, then synced ones, then the
//!   Project's folders, then added folders (`ln = [...policy, ...user,
//!   ...synced, ...project, ...added, ...]`), each folder's entries sorted by
//!   `skill.name.localeCompare`, and skips an entry whose `SKILL.md` has the
//!   same `realpath` as one already loaded ("Skipping duplicate skill ...
//!   same file already loaded"). So only the first entry's name is the
//!   Skill's key (see [`skill_keys`] and [`load_order`]).
//!
//! Its docs (code.claude.com/docs/en/skills) say "Each key is a skill name"
//! and "In user, project, and local settings, Claude Code matches entries
//! against skill names only", without saying which name. So iskillo reads and
//! writes the folder entry's name only (see [`skill_keys`]). Not settled: other
//! Claude Code versions (2.1.332 and 2.1.333 were read); what Claude Code does
//! when two different Skills it loads share a folder name (iskillo refuses to
//! switch either alone); the organization's own Skills folder, which iskillo
//! doesn't read; and `localeCompare`'s order, which [`load_order`] follows for
//! plain names (letters, digits, `-`, `_`, `.`) but not for every script.

use super::folder::{self, Read};
use super::sources::{self, Origin, Stores};
use super::{
    Found, HarnessEntry, Item, ItemKind, Listing, NotPossible, Paths, Placement, Problem, Source,
    State,
};
use crate::detect::{description, join};
use crate::library::SkillLock;
use crate::plugins::claude_code as plugins;
use crate::{Harness, Platform};
use serde_json::{Map, Value};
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

    let mut found: Vec<Found> = Vec::new();
    // Each SKILL.md once, from the entry Claude Code loads it from first; the
    // others are more paths to the same Skill (module docs).
    let mut loaded: Vec<(std::path::PathBuf, usize)> = Vec::new();
    for rel in description.skill_folders {
        let mut reads = folder::read(&join(home, rel));
        reads.sort_by(|a, b| load_order(read_name(a), read_name(b)));
        for read in reads {
            match read {
                Read::Skill(entry) => {
                    let file = skill_file(&entry.resolved);
                    if let Some((_, at)) = loaded.iter().find(|(f, _)| *f == file) {
                        let seen = folder::shown(home, &entry.seen_at);
                        found[*at].item.harnesses[0].seen_at.push(seen);
                        continue;
                    }
                    loaded.push((file, found.len()));
                    found.push(from_folder(home, &stores, lock.as_ref(), &settings, entry));
                }
                Read::Dangling { link, target } => problems.push(Problem::DanglingLink {
                    harness: HARNESS,
                    link: folder::shown(home, &link),
                    target,
                }),
                Read::Unreadable { file, reason } => {
                    folder::report_unreadable(home, &file, reason, problems);
                }
            }
        }
    }
    found.extend(plugin_skills(
        home,
        paths.claude_code_system,
        project,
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
    // Claude Code keys `skillOverrides` by the folder entry's name, not
    // SKILL.md's (Orchestra's `awq` folder is `awq-quantization`).
    let (state, listing, no_switch) = settings.skill_state(&entry.folder_name);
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
                listing,
                no_switch,
                library_gone: false,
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
/// in a Project the highest settings file that has it), and only that, so
/// they're managed elsewhere. A Plugin's Skills are wherever its manifest puts
/// them, nested folders included (see [`plugins::skill_folders`]).
fn plugin_skills(
    home: &Path,
    system: &Path,
    project: Option<&Path>,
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
            // `skillOverrides` doesn't reach a Plugin's Skills (module docs).
            let state = if plugin_on { State::On } else { State::Off };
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
                        listing: None,
                        no_switch: None,
                        library_gone: false,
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
    skill_overrides: Map<String, Value>,
    managed: Map<String, Value>,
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
        Settings {
            skill_overrides: super::project::skill_overrides(Some(&json)),
            managed: managed_overrides(paths, home, problems),
        }
    }

    /// What Claude Code makes of the Skill it knows by `key`, and why it
    /// can't be switched Everywhere, if it can't.
    fn skill_state(&self, key: &str) -> (State, Option<Listing>, Option<NotPossible>) {
        if let Some(value) = self.managed.get(key) {
            let (state, listing) = meaning(Some(value));
            return (state, listing, Some(NotPossible::Organization));
        }
        let (state, listing) = meaning(self.skill_overrides.get(key));
        (
            state,
            listing,
            listing.map(|_| NotPossible::ClaudeCodeListing),
        )
    }
}

/// What one `skillOverrides` value means (module docs): off only for
/// `"off"`; on otherwise, with how it's listed when that's not in full.
pub(crate) fn meaning(value: Option<&Value>) -> (State, Option<Listing>) {
    match value.and_then(Value::as_str) {
        Some("off") => (State::Off, None),
        other => (State::On, listing_of(other)),
    }
}

/// The [`Listing`] a `skillOverrides` value is, if it's one iskillo never
/// writes.
pub(crate) fn listing_of(value: Option<&str>) -> Option<Listing> {
    match value {
        Some("name-only") => Some(Listing::NameOnly),
        Some("user-invocable-only") => Some(Listing::UserInvocableOnly),
        _ => None,
    }
}

/// The organization's `skillOverrides`: `managed-settings.json` in Claude
/// Code's system folder with `managed-settings.d/*.json` merged over it, as
/// for Plugins (see [`crate::plugins::claude_code`]). Claude Code 2.1.332
/// reads these as `policySettings`, which `B` and `VKt` treat as fixed: the
/// value applies over every other file and its `/skills` menu can't change
/// it. Settings delivered from claude.ai or by MDM can't be read here.
pub(crate) fn managed_overrides(
    paths: &Paths<'_>,
    home: &Path,
    problems: &mut Vec<Problem>,
) -> Map<String, Value> {
    let mut managed = Map::new();
    for file in plugins::managed_files(paths.claude_code_system) {
        match paths.json(&file) {
            Ok(json) => managed.extend(super::project::skill_overrides(json.as_ref())),
            Err(reason) => problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            }),
        }
    }
    managed
}

/// The keys Claude Code honours for the Skill in `entry` in `skillOverrides`:
/// the name of the folder entry it loads it from, the first of `seen_at`,
/// which the inventory keeps in Claude Code's load order (module docs). Its
/// other entries for the same SKILL.md are skipped, so their names aren't
/// keys for it.
pub(crate) fn skill_keys(entry: &HarnessEntry) -> Vec<String> {
    entry
        .seen_at
        .first()
        .and_then(|seen| seen.path.file_name())
        .map(|name| vec![name.to_string_lossy().into_owned()])
        .unwrap_or_default()
}

/// The order Claude Code loads one Skills folder's entries in: by name, as
/// JavaScript's `localeCompare` sorts them (ICU's root collation): letters by
/// letter whatever their case, punctuation before digits before letters, then
/// lower case before upper case.
pub(crate) fn load_order(a: &str, b: &str) -> std::cmp::Ordering {
    let primary = |s: &str| -> Vec<(u8, char)> {
        s.chars()
            .map(|c| {
                let class = if c.is_alphabetic() {
                    2
                } else if c.is_numeric() {
                    1
                } else {
                    0
                };
                (class, c.to_lowercase().next().unwrap_or(c))
            })
            .collect()
    };
    let case = |s: &str| -> Vec<bool> { s.chars().map(char::is_uppercase).collect() };
    primary(a)
        .cmp(&primary(b))
        .then_with(|| case(a).cmp(&case(b)))
        .then_with(|| a.cmp(b))
}

/// The real path of a Skill's `SKILL.md`, which Claude Code loads once.
pub(crate) fn skill_file(folder: &Path) -> std::path::PathBuf {
    let file = folder.join("SKILL.md");
    folder::canonical(&file).unwrap_or(file)
}

pub(crate) fn read_name(read: &Read) -> &str {
    match read {
        Read::Skill(entry) => &entry.folder_name,
        Read::Dangling { link, .. } | Read::Unreadable { file: link, .. } => link
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default(),
    }
}
