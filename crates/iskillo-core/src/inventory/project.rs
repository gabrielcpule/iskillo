//! Project scope: the Project's own Skills, and for every Skill whether each
//! Harness follows its Everywhere setting there or the Project has a setting
//! of its own (an exception), tagged Just me or Shared via git.
//!
//! Verified per Harness (November 2026):
//!
//! - Claude Code reads `skillOverrides` from the user's settings, the
//!   Project's `.claude/settings.json` (Shared via git) and its
//!   `.claude/settings.local.json` (Just me), the last winning for each Skill
//!   name: "Project local" over "Shared project" over "User"
//!   (https://code.claude.com/docs/en/settings#settings-precedence), and the
//!   `/skills` menu itself saves to `.claude/settings.local.json`
//!   (https://code.claude.com/docs/en/skills). In a git repository Claude
//!   Code keeps that local file at the repository root; outside one, when
//!   the root is the home folder, or on Windows, next to `.claude/settings.json`
//!   (see [`claude_local_settings`]). Project Skills are in `.claude/skills`.
//! - Codex reads `[[skills.config]]` only from the user's `config.toml` and
//!   session flags (`skill_config_rules_from_stack` in
//!   `codex-rs/config/src/skills_config.rs` skips Project layers), so a
//!   Project's `.codex/config.toml` can't turn a Skill on or off, and a Skill
//!   Codex sees everywhere is on or off everywhere. A Skill in the Project's
//!   own `.agents/skills` (https://learn.chatgpt.com/docs/build-skills, REPO
//!   scope) can be: a path rule for its `SKILL.md` in the user's
//!   `config.toml` reaches only that Project, and only that user (Just me).
//!   That holds only while Codex sees it nowhere else: a path rule is keyed
//!   by the real `SKILL.md`, so for a Skill whose files sit in the Project
//!   but which `~/.agents/skills` links to, it would reach every Project.
//! - OpenCode merges the Project's `opencode.json(c)` (and
//!   `.opencode/opencode.json(c)`) over the global settings and applies their
//!   `permissions` rules after the global ones (see
//!   [`crate::opencode::project_settings_files`]). It has no per-user Project
//!   file and no Project key in the global settings, so a Project setting is
//!   always Shared via git. Its Project Skills are in `.opencode/skills`,
//!   `.claude/skills` and `.agents/skills` (https://opencode.ai/docs/skills/).
//!
//! The Harnesses also read these folders and files in folders above the one
//! they're started in, up to the repository root. iskillo reads them in the
//! Project's own folder.

use super::folder::{self, Read};
use super::{
    Found, HarnessEntry, Item, ItemKind, Listing, NotPossible, Paths, Placement, Problem,
    ProjectSetting, ProjectSwitch, Source, State, codex,
};
use crate::detect::join;
use crate::opencode::{self, Rule};
use crate::read::Fence;
use crate::{Harness, Platform, Sharing};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The folders in a Project each Harness loads Skills from.
pub(crate) fn skill_folders(harness: Harness) -> &'static [&'static str] {
    match harness {
        Harness::ClaudeCode => &[".claude/skills"],
        Harness::Codex => &[".agents/skills"],
        Harness::OpenCode => &[".opencode/skills", ".claude/skills", ".agents/skills"],
    }
}

/// Claude Code's shared Project settings file.
pub(crate) fn claude_shared_settings(project: &Path) -> PathBuf {
    join(project, ".claude/settings.json")
}

/// The Just-me settings file beside `project`'s `.claude/settings.json`:
/// where an older Claude Code kept it, and where it keeps it when the
/// Project isn't in a git repository (see [`claude_local_settings`]).
pub(crate) fn claude_beside_settings(project: &Path) -> PathBuf {
    join(project, ".claude/settings.local.json")
}

/// Claude Code's Just-me settings file for `project`: at the root of its git
/// repository (the main checkout's root for a worktree), unless the Project
/// isn't in one, the root is the home folder, or this is Windows; then next
/// to `.claude/settings.json` (https://code.claude.com/docs/en/settings,
/// "Where Claude Code keeps the local file in a git repository").
pub(crate) fn claude_local_settings(home: &Path, project: &Path, platform: Platform) -> PathBuf {
    let beside = claude_beside_settings(project);
    if platform == Platform::Windows {
        return beside;
    }
    let Some(root) = repository_root(project) else {
        return beside;
    };
    let home = folder::canonical(home).unwrap_or_else(|_| home.to_path_buf());
    if root == home {
        return beside;
    }
    join(&root, ".claude/settings.local.json")
}

/// The root of the git repository `folder` is in: the nearest folder (itself
/// or above) with a `.git`, or for a worktree its main checkout.
pub(crate) fn repository_root(folder: &Path) -> Option<PathBuf> {
    let mut at = Some(folder);
    while let Some(here) = at {
        let dot_git = here.join(".git");
        if dot_git.is_dir() {
            return Some(here.to_path_buf());
        }
        if dot_git.is_file() {
            return crate::projects::main_checkout_of_worktree(here)
                .or_else(|| Some(here.to_path_buf()));
        }
        at = here.parent();
    }
    None
}

/// Adds the Project's own Skills: entries for every Harness in `harnesses`
/// that reads the folder they're in, on Items matched by real folder, and
/// new Items (Source [`Source::Project`]) for Skills only the Project has.
/// `opencode_reads_claude`: whether OpenCode reads `.claude/skills` at all.
pub(super) fn add_skills(
    paths: &Paths<'_>,
    project: &Path,
    harnesses: &[Harness],
    opencode_reads_claude: bool,
    found: &mut Vec<Found>,
    problems: &mut Vec<Problem>,
) {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let fence = Fence::of(&home, project);
    for &harness in harnesses {
        for rel in skill_folders(harness) {
            if harness == Harness::OpenCode
                && !opencode_reads_claude
                && *rel == crate::opencode::CLAUDE_SKILLS
            {
                continue;
            }
            let place = join(project, rel);
            let mut reads = folder::read_in(&place, &fence);
            if harness == Harness::ClaudeCode {
                // After the user's own folder, in the order Claude Code loads
                // them, so a Skill's first path is the one it loads it from.
                reads.sort_by(|a, b| {
                    super::claude_code::load_order(
                        super::claude_code::read_name(a),
                        super::claude_code::read_name(b),
                    )
                });
            }
            for read in reads {
                let entry = match read {
                    Read::Skill(entry) => entry,
                    Read::Dangling { link, target } => {
                        let link = folder::shown(&home, &link);
                        if !problems.iter().any(
                            |p| matches!(p, Problem::DanglingLink { link: l, .. } if *l == link),
                        ) {
                            problems.push(Problem::DanglingLink {
                                harness,
                                link,
                                target,
                            });
                        }
                        continue;
                    }
                    Read::Unreadable { file, reason } => {
                        folder::report_unreadable(&home, &file, reason, problems);
                        continue;
                    }
                };
                let seen = folder::shown(&home, &entry.seen_at);
                let at = match found
                    .iter()
                    .position(|f| f.item.folder.path == entry.resolved)
                {
                    Some(at) => at,
                    None => {
                        let group_id = format!("project:{rel}");
                        found.push(Found {
                            item: Item {
                                id: format!("{group_id}/{}", entry.folder_name),
                                kind: ItemKind::Skill,
                                name: entry
                                    .skill
                                    .name
                                    .clone()
                                    .unwrap_or_else(|| entry.folder_name.clone()),
                                description: entry.skill.description.clone(),
                                category: None,
                                folder: folder::shown(&home, &entry.resolved),
                                harnesses: Vec::new(),
                                unseen: Vec::new(),
                            },
                            group_id,
                            source: Source::Project,
                            place: Some(folder::shown(&home, &place)),
                        });
                        found.len() - 1
                    }
                };
                let item = &mut found[at].item;
                match item.harnesses.iter_mut().find(|e| e.harness == harness) {
                    Some(existing) => {
                        if !existing.seen_at.contains(&seen) {
                            existing.seen_at.push(seen);
                        }
                    }
                    None => {
                        item.harnesses.push(HarnessEntry {
                            harness,
                            // Worked out by `settle`.
                            state: State::On,
                            placement: if entry.linked {
                                Placement::Linked
                            } else {
                                Placement::OwnFolder
                            },
                            seen_at: vec![seen],
                            project: None,
                            listing: None,
                            no_switch: None,
                            library_gone: false,
                        });
                        item.harnesses.sort_by_key(|e| e.harness);
                    }
                }
            }
        }
    }
}

/// Works out every entry's state in the Project and its [`ProjectSetting`].
pub(super) fn settle(
    paths: &Paths<'_>,
    project: &Path,
    found: &mut [Found],
    problems: &mut Vec<Problem>,
) {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let claude = ClaudeLayers::read(paths, &home, project, problems);
    let codex_rules = read_codex_rules(paths, &home);
    let opencode_global = super::opencode::read_rules(paths, &home, &mut Vec::new());
    let opencode_project = read_opencode_project_rules(paths, &home, project, problems);
    let codex_folder = join(project, ".agents/skills");
    for found in found.iter_mut() {
        let item = &mut found.item;
        for entry in &mut item.harnesses {
            if entry.placement == Placement::ManagedElsewhere {
                continue;
            }
            let folder_name = entry
                .seen_at
                .first()
                .and_then(|seen| seen.path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (state, setting) = match entry.harness {
                Harness::ClaudeCode => {
                    let said = claude.setting(&super::claude_code::skill_keys(entry));
                    entry.listing = said.listing;
                    entry.no_switch = said.no_switch;
                    (said.state, said.setting)
                }
                Harness::Codex => {
                    let state = codex_rules.state(&item.name, &item.folder.path);
                    // A path rule reaches every place Codex loads the Skill
                    // from, wherever its real files are: it's for this
                    // Project only when Codex sees it nowhere else.
                    // The rule is keyed by the real `SKILL.md`, so its files
                    // must be the Project's own too: another Project linking
                    // to the same folder would follow the rule.
                    let only_here = !entry.seen_at.is_empty()
                        && entry
                            .seen_at
                            .iter()
                            .all(|seen| seen.path.starts_with(&codex_folder))
                        && item.folder.path.starts_with(project);
                    if only_here {
                        let set_here = codex_rules
                            .has_path_rule(&item.folder.path)
                            .then_some(Sharing::JustMe);
                        (
                            state,
                            ProjectSetting {
                                everywhere: codex_rules
                                    .state_by_name(&item.name, &item.folder.path),
                                set_here,
                                switch: ProjectSwitch::Saves {
                                    sharing: Sharing::JustMe,
                                    choices: vec![Sharing::JustMe],
                                },
                            },
                        )
                    } else {
                        (
                            state,
                            ProjectSetting {
                                everywhere: state,
                                set_here: None,
                                switch: ProjectSwitch::NotPossible {
                                    reason: NotPossible::CodexSwitchesAreEverywhere,
                                },
                            },
                        )
                    }
                }
                Harness::OpenCode => {
                    let mut rules = opencode_global.clone();
                    rules.extend(opencode_project.iter().cloned());
                    (
                        opencode::skill_state(&rules, &folder_name),
                        ProjectSetting {
                            everywhere: opencode::skill_state(&opencode_global, &folder_name),
                            set_here: opencode::any_rule_for(&opencode_project, &folder_name)
                                .then_some(Sharing::SharedViaGit),
                            switch: ProjectSwitch::Saves {
                                sharing: Sharing::SharedViaGit,
                                choices: vec![Sharing::SharedViaGit],
                            },
                        },
                    )
                }
            };
            entry.state = state;
            entry.project = Some(setting);
        }
    }
}

/// Claude Code's `skillOverrides` in the files that apply in a Project:
/// the user's, the Project's shared and Just-me files, and the
/// organization's, which wins over all of them.
struct ClaudeLayers {
    user: Map<String, Value>,
    shared: Map<String, Value>,
    local: Map<String, Value>,
    managed: Map<String, Value>,
}

/// What Claude Code's settings give one Skill in a Project.
struct ClaudeSaid {
    state: State,
    listing: Option<Listing>,
    no_switch: Option<NotPossible>,
    setting: ProjectSetting,
}

impl ClaudeLayers {
    fn read(
        paths: &Paths<'_>,
        home: &Path,
        project: &Path,
        problems: &mut Vec<Problem>,
    ) -> ClaudeLayers {
        let fence = Fence::of(home, project);
        let mut read = |path: PathBuf| -> Map<String, Value> {
            match paths.json_in(&fence, &path) {
                Ok(json) => skill_overrides(json.as_ref()),
                Err(reason) => {
                    let file = folder::shown(home, &path);
                    if !problems
                        .iter()
                        .any(|p| matches!(p, Problem::UnreadableFile { file: f, .. } if *f == file))
                    {
                        problems.push(Problem::UnreadableFile { file, reason });
                    }
                    Map::new()
                }
            }
        };
        let user = read(join(home, ".claude/settings.json"));
        let shared = read(claude_shared_settings(project));
        // An older Claude Code kept the local file in the folder it started
        // in; it still reads that one, under the root's.
        let beside = join(project, ".claude/settings.local.json");
        let root = claude_local_settings(home, project, crate::Platform::current());
        let mut local = if root != beside {
            read(beside)
        } else {
            Map::new()
        };
        local.extend(read(root));
        ClaudeLayers {
            user,
            shared,
            local,
            managed: super::claude_code::managed_overrides(paths, home, problems),
        }
    }

    /// What Claude Code makes of a Skill it honours `keys` for (see
    /// [`super::claude_code::skill_keys`]) in the Project. It loads it under
    /// each key, so it's off only when every one is. The organization's
    /// value can't be switched from here; nor can a [`Listing`] in the file a
    /// switch would write, which iskillo never overwrites (a Just-me one
    /// rules out both ways of saving: saving shared removes it).
    fn setting(&self, keys: &[String]) -> ClaudeSaid {
        let all = [&self.managed, &self.local, &self.shared, &self.user];
        let state = off_under_all(&all, keys);
        let everywhere = off_under_all(&[&self.managed, &self.user], keys);
        let listing = match state {
            State::On => keys.iter().find_map(|key| {
                let value = all.iter().find_map(|layer| layer.get(key));
                super::claude_code::listing_of(value.and_then(Value::as_str))
            }),
            State::Off => None,
        };
        let has = |layer: &Map<String, Value>| keys.iter().any(|key| layer.contains_key(key));
        let lists = |layer: &Map<String, Value>| {
            keys.iter().any(|key| {
                super::claude_code::listing_of(layer.get(key).and_then(Value::as_str)).is_some()
            })
        };
        let no_switch = if has(&self.managed) {
            Some(NotPossible::Organization)
        } else if lists(&self.local) {
            Some(NotPossible::ClaudeCodeListing)
        } else {
            None
        };
        let set_here = if no_switch == Some(NotPossible::Organization) {
            None
        } else if has(&self.local) {
            Some(Sharing::JustMe)
        } else if has(&self.shared) {
            Some(Sharing::SharedViaGit)
        } else {
            None
        };
        let switch = match no_switch {
            Some(reason) => ProjectSwitch::NotPossible { reason },
            None if lists(&self.shared) => ProjectSwitch::Saves {
                sharing: Sharing::JustMe,
                choices: vec![Sharing::JustMe],
            },
            None => ProjectSwitch::Saves {
                sharing: Sharing::JustMe,
                choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
            },
        };
        ClaudeSaid {
            state,
            listing,
            no_switch,
            setting: ProjectSetting {
                everywhere,
                set_here,
                switch,
            },
        }
    }
}

/// Off when, for every one of `keys`, the first of `layers` (highest first)
/// that has it says `"off"`; on otherwise, and with no keys.
pub(crate) fn off_under_all(layers: &[&Map<String, Value>], keys: &[String]) -> State {
    let off = |key: &String| {
        let value = layers.iter().find_map(|layer| layer.get(key));
        state_of(value.and_then(Value::as_str)) == State::Off
    };
    if !keys.is_empty() && keys.iter().all(off) {
        State::Off
    } else {
        State::On
    }
}

/// The `skillOverrides` object in a parsed settings file.
pub(crate) fn skill_overrides(json: Option<&Value>) -> Map<String, Value> {
    json.and_then(|json| json.get("skillOverrides"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Off only for `"off"`; every other value still lists the Skill.
pub(crate) fn state_of(value: Option<&str>) -> State {
    if value == Some("off") {
        State::Off
    } else {
        State::On
    }
}

fn read_codex_rules(paths: &Paths<'_>, home: &Path) -> codex::SkillRules {
    paths
        .text(&join(
            home,
            crate::detect::description(Harness::Codex).skill_switches,
        ))
        .ok()
        .and_then(|text| codex::SkillRules::parse(&text).ok())
        .unwrap_or_default()
}

/// The `permissions` rules in the Project's OpenCode settings files, in the
/// order OpenCode applies them.
pub(crate) fn read_opencode_project_rules(
    paths: &Paths<'_>,
    home: &Path,
    project: &Path,
    problems: &mut Vec<Problem>,
) -> Vec<Rule> {
    let mut rules = Vec::new();
    let fence = Fence::of(home, project);
    let files = opencode::every_project_settings_file(project);
    for file in files.into_iter().filter(|file| paths.has(file)) {
        let parsed = paths
            .text_in(&fence, &file)
            .map_err(|e| e.to_string())
            .and_then(|text| opencode::parse(&text));
        match parsed {
            Ok(settings) => rules.extend(opencode::rules_in(&settings)),
            Err(reason) => problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            }),
        }
    }
    rules
}
