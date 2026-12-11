//! Codex's Global Skills: the Library, which Codex reads natively, and its
//! own `~/.codex/skills`, each switched by `[[skills.config]]` in
//! `~/.codex/config.toml`.
//!
//! Verified against Codex's docs and source (November 2026):
//!
//! - <https://learn.chatgpt.com/docs/build-skills> (was
//!   developers.openai.com/codex/skills): the User scope is
//!   `$HOME/.agents/skills`; "Codex supports symlinked skill folders and
//!   follows the symlink target".
//! - `codex-rs/ext/skills/src/host_roots.rs`: Codex still reads
//!   `$CODEX_HOME/skills` ("Deprecated user skills location ... kept for
//!   backward compatibility") and its bundled Skills from
//!   `$CODEX_HOME/skills/.system` (hidden, so not listed here).
//! - <https://developers.openai.com/codex/config-reference>: `skills.config`
//!   is an array of `{ path | name, enabled }`. "`path`: Absolute path to one
//!   `SKILL.md` file"; "`name`: Match every skill with this exact name.
//!   Specify either `name` or `path` for each entry"; "If several rules match
//!   a skill, the last one wins." Codex compares paths after resolving links
//!   (`normalize_skill_config_path` canonicalises them).

use super::folder::{self, Read};
use super::sources::{self, Origin, Stores};
use super::{Found, HarnessEntry, Item, ItemKind, Paths, Placement, Problem, Source, State};
use crate::Harness;
use crate::detect::{description, join};
use crate::library;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::Codex;

/// The group of plain folders in Codex's own Skills folder. Claude Code's
/// plain folders are the group `folder`.
const OWN_FOLDER_GROUP: &str = "folder:codex";

/// Whether Codex is on the machine: its settings folder exists.
pub(super) fn on_machine(paths: &Paths<'_>) -> bool {
    join(paths.home, description(HARNESS).folder).is_dir()
}

/// Adds Codex's entry to every Item in `found` that Codex also sees (matched
/// by real folder), and new Items for Skills only Codex sees.
pub(super) fn add_global_skills(
    paths: &Paths<'_>,
    found: &mut Vec<Found>,
    problems: &mut Vec<Problem>,
) {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let home = home.as_path();
    let description = description(HARNESS);
    let switches = join(home, description.skill_switches);
    let rules = match paths.text(&switches) {
        Ok(text) => SkillRules::parse(&text).unwrap_or_else(|reason| {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &switches),
                reason,
            });
            SkillRules::default()
        }),
        Err(_) => SkillRules::default(),
    };
    // Claude Code's adapter already reports a lock it can't read.
    let lock = sources::read_lock(home, paths.xdg_state_home, &mut Vec::new());
    let stores = Stores::in_home(home);

    for rel in description.skill_folders {
        let native = *rel == library::FOLDER;
        for read in folder::read(&join(home, rel)) {
            let entry = match read {
                Read::Skill(entry) => entry,
                Read::Dangling { link, target } => {
                    problems.push(Problem::DanglingLink {
                        harness: HARNESS,
                        link: folder::shown(home, &link),
                        target,
                    });
                    continue;
                }
                Read::Unreadable { file, reason } => {
                    folder::report_unreadable(home, &file, reason, problems);
                    continue;
                }
            };
            let name = entry
                .skill
                .name
                .clone()
                .unwrap_or_else(|| entry.folder_name.clone());
            let seen_at = folder::shown(home, &entry.seen_at);
            let state = rules.state(&name, &entry.resolved);
            let placement = if native {
                Placement::Native
            } else if entry.linked {
                Placement::Linked
            } else {
                Placement::OwnFolder
            };

            if let Some(existing) = found
                .iter_mut()
                .find(|found| found.item.folder.path == entry.resolved)
            {
                match existing
                    .item
                    .harnesses
                    .iter_mut()
                    .find(|e| e.harness == HARNESS)
                {
                    Some(codex) => codex.seen_at.push(seen_at),
                    None => existing.item.harnesses.push(HarnessEntry {
                        harness: HARNESS,
                        state,
                        placement,
                        seen_at: vec![seen_at],
                        project: None,
                        listing: None,
                        no_switch: None,
                        library_gone: false,
                    }),
                }
                continue;
            }

            let Origin {
                mut group_id,
                source,
                place,
                category,
            } = sources::origin(home, &stores, lock.as_ref(), &entry);
            if source == Source::Folder {
                // Codex's own folder, apart from Claude Code's.
                group_id = OWN_FOLDER_GROUP.to_owned();
            }
            found.push(Found {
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
                        seen_at: vec![seen_at],
                        project: None,
                        listing: None,
                        no_switch: None,
                        library_gone: false,
                    }],
                    unseen: Vec::new(),
                },
                group_id,
                source,
                place,
            });
        }
    }
}

/// The `[[skills.config]]` rules in a Codex `config.toml`, in file order.
#[derive(Debug, Default)]
pub(crate) struct SkillRules {
    rules: Vec<Rule>,
}

#[derive(Debug)]
struct Rule {
    selector: Selector,
    enabled: bool,
}

#[derive(Debug)]
enum Selector {
    /// One `SKILL.md`, compared after resolving links.
    Path(PathBuf),
    /// Every Skill with this name.
    Name(String),
}

impl SkillRules {
    /// Reads the rules from a `config.toml`'s text. Entries Codex would
    /// ignore (no selector, both selectors, no `enabled`) are skipped.
    pub(crate) fn parse(text: &str) -> Result<SkillRules, String> {
        let table = crate::parse::toml_table(text)?;
        let entries = table
            .get("skills")
            .and_then(|skills| skills.get("config"))
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let rules = entries
            .iter()
            .filter_map(|entry| {
                let enabled = entry.get("enabled")?.as_bool()?;
                let path = entry.get("path").and_then(toml::Value::as_str);
                let name = entry
                    .get("name")
                    .and_then(toml::Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty());
                let selector = match (path, name) {
                    (Some(path), None) => Selector::Path(resolved(Path::new(path))),
                    (None, Some(name)) => Selector::Name(name.to_owned()),
                    _ => return None,
                };
                Some(Rule { selector, enabled })
            })
            .collect();
        Ok(SkillRules { rules })
    }

    /// Whether Codex loads the Skill named `name` whose files are in
    /// `folder`: the last rule that matches it decides; on when none does.
    pub(crate) fn state(&self, name: &str, folder: &Path) -> State {
        self.state_with(name, folder, true)
    }

    /// Whether a rule names exactly the Skill whose files are in `folder`
    /// by its path.
    pub(crate) fn has_path_rule(&self, folder: &Path) -> bool {
        let skill_md = resolved(&folder.join("SKILL.md"));
        self.rules
            .iter()
            .any(|rule| matches!(&rule.selector, Selector::Path(path) if *path == skill_md))
    }

    /// The state without the rules that name this Skill by its path: what
    /// the rules for every Skill of that name give it.
    pub(crate) fn state_by_name(&self, name: &str, folder: &Path) -> State {
        self.state_with(name, folder, false)
    }

    fn state_with(&self, name: &str, folder: &Path, by_path: bool) -> State {
        let skill_md = resolved(&folder.join("SKILL.md"));
        let enabled = self
            .rules
            .iter()
            .rev()
            .find(|rule| match &rule.selector {
                Selector::Path(path) => by_path && *path == skill_md,
                Selector::Name(rule_name) => rule_name == name,
            })
            .is_none_or(|rule| rule.enabled);
        if enabled { State::On } else { State::Off }
    }
}

/// `path` with links resolved, as Codex compares it; as given when it doesn't
/// exist.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    folder::canonical(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Adds the Skills of Codex's Plugins (in `project`, or everywhere): managed
/// elsewhere, since the Plugin's own switch turns them on and off. One group
/// per Plugin, apart from Claude Code Plugins of the same name.
pub(super) fn add_plugin_skills(paths: &Paths<'_>, project: Option<&Path>, found: &mut Vec<Found>) {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    for (plugin, folders) in crate::plugins::codex::plugin_skills(&home, project) {
        let group_id = format!("plugin:codex:{}", plugin.key);
        for skill_folder in folders {
            let Some(skill) = folder::skill_md(&skill_folder) else {
                continue;
            };
            let folder_name = skill_folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            found.push(Found {
                group_id: group_id.clone(),
                source: Source::Plugin {
                    plugin: plugin.name.clone(),
                    marketplace: plugin.marketplace.clone(),
                },
                place: plugin.folder.clone(),
                item: Item {
                    id: format!("{group_id}/{folder_name}"),
                    kind: ItemKind::Skill,
                    name: skill.name.unwrap_or_else(|| folder_name.clone()),
                    description: skill.description,
                    category: None,
                    folder: folder::shown(&home, &skill_folder),
                    harnesses: vec![HarnessEntry {
                        harness: HARNESS,
                        state: plugin.state,
                        placement: Placement::ManagedElsewhere,
                        seen_at: vec![folder::shown(&home, &skill_folder)],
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
}
