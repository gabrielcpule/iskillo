//! Install a Skill from the copy a Safety Check checked (#30).
//!
//! What an install does, in one plan and one Activity entry:
//!
//! - copies the Skill's folder from the checked copy into the Library
//!   (`~/.agents/skills/<name>`), plain files only, checked against its git
//!   tree hash before and after (ADRs 0001, 0005, 0007);
//! - records it in the `npx skills` lock the way `npx skills` does, through
//!   [`LockWrite`] so every other byte of the lock stays;
//! - Links it into the Harnesses that don't read the Library (Claude Code),
//!   only when they're picked; Codex and OpenCode read it natively, so they
//!   get no link and no copy;
//! - turns it off in every Native Harness that wasn't picked, with that
//!   Harness's own switch (ADR 0002);
//! - in a Project: turns it off Everywhere and on in that Project, Just me
//!   where the Harness can (ADR 0006). Codex can't switch a Library Skill
//!   for one Project (ADR 0008), so picking Codex there means Everywhere in
//!   Codex. OpenCode has no Just me, so it's Shared via git and starts
//!   unpicked.
//!
//! With high-risk Findings, it only starts on when the user acknowledged the
//! risk; otherwise it's installed off. Nothing in the Skill runs.

use crate::clock;
use crate::config_doc::Format;
use crate::detect::{description, join};
use crate::folders;
use crate::inventory::claude_code::skill_keys;
use crate::inventory::project as inventory_project;
use crate::inventory::{
    self, HarnessEntry, Item, ItemKind, Listing, Placement, Scope, State, folder,
};
use crate::library::{self, LockWrite};
use crate::opencode;
use crate::plan::{Change, FileWrite, FolderWrite, Plan, Sharing, Step};
use crate::safety::{CheckedCopy, Severity, SkillEntry};
use crate::turn::{ClaudeKeys, Edited, remove_overrides, unreadable};
use crate::writes::{WriteError, read_optional};
use crate::{ActivityEntry, Harness, Iskillo, ShownPath, TurnError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// What the user picked in the Install dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallChoices {
    /// Which Skill in the checked copy, by its `SKILL.md`'s path in it (or
    /// its name, when no other has it). `None` when it has just one.
    pub skill: Option<String>,
    /// Which Plugin, by its manifest's path in the checked copy (or its
    /// name), to install a Plugin rather than a Skill (#31).
    pub plugin: Option<String>,
    /// The MCP Server its `server.json` describes, by name, to install that
    /// rather than a Skill (#31).
    pub mcp_server: Option<String>,
    /// Where: `None` for Everywhere, or the Project's folder.
    pub project: Option<PathBuf>,
    /// Which Harnesses get it, each with its sharing choice (in a Project).
    /// `None` asks for the defaults: every Harness Everywhere; in a Project,
    /// Claude Code Just me, with Codex and OpenCode left out (they can't
    /// keep it to this Project for just you).
    pub harnesses: Option<Vec<HarnessChoice>>,
    /// "Turn on right after installing".
    pub turn_on: bool,
    /// The single risk confirmation, needed to turn on a Skill with
    /// high-risk Findings.
    pub risk_acknowledged: bool,
}

/// One picked Harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessChoice {
    pub harness: Harness,
    /// In a Project: who its setting reaches. `None` for its default.
    #[serde(default)]
    pub sharing: Option<Sharing>,
}

/// An install worked out but not yet made: what the Install dialog shows.
/// Serialized without any file's contents, and never deserialized (see
/// [`crate::plan`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    /// What it installs: a Skill, a Plugin or an MCP Server.
    #[serde(default)]
    pub kind: ItemKind,
    /// The choices it was planned from, with every default filled in.
    pub choices: InstallChoices,
    /// The Item's name (a Skill's, a Plugin's or an MCP Server's).
    pub skill: String,
    /// Its id in the inventory once installed, so My setup can highlight it.
    pub item_id: String,
    /// Each Harness on this computer: whether it's picked, how it can save
    /// in a Project, and what to say under it.
    pub targets: Vec<InstallTarget>,
    /// What will happen, for "What will happen" (the UI words it).
    pub outcome: InstallOutcome,
    /// The steps and the exact writes ("Show steps and files").
    pub plan: Plan,
    /// Whether the Safety Check found high-risk Findings, so turning it on
    /// needs the risk confirmation.
    pub high_risk: bool,
    /// When it was planned, as written into the lock (`installedAt`).
    pub at: String,
    /// An MCP Server's environment variables the user has to set before it
    /// works ("Needs setup"): their names only, never a value.
    #[serde(default)]
    pub needs_setup: Vec<NeedsSetup>,
    /// The exact version it installs, when it has one (an MCP Server's
    /// package, ADR 0005).
    #[serde(default)]
    pub version: Option<String>,
}

/// An environment variable an installed MCP Server reads, which the user
/// sets: the UI words the steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedsSetup {
    pub variable: String,
    /// The AI tools that read it for this server.
    pub harnesses: Vec<Harness>,
}

/// One Harness in the Install dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallTarget {
    pub harness: Harness,
    pub ticked: bool,
    /// In a Project, how its setting saves when ticked; `None` Everywhere
    /// and for Codex (which has one setting, used everywhere).
    pub sharing: Option<Sharing>,
    /// In a Project, the sharing choices it offers.
    pub sharing_choices: Vec<Sharing>,
    /// It reads the Library itself (Native), so it sees the Skill unless
    /// it's turned off there.
    pub reads_library: bool,
    pub notes: Vec<TargetNote>,
}

/// What to say under a Harness in the Install dialog. The UI words each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetNote {
    /// Not picked, but it reads the Library: iskillo turns it off there.
    TurnedOffThere,
    /// In a Project: Codex has one setting for a Library Skill, used
    /// everywhere (ADR 0008). Ticked, it gets it everywhere.
    EverywhereOnly,
    /// In a Project: OpenCode has no Just me, so its setting is Shared via
    /// git.
    NoJustMe,
    /// It can't load this Item: a Plugin in a format it doesn't read, or an
    /// MCP Server over a transport it doesn't have.
    CantLoad,
    /// It has no off switch for this everywhere (Claude Code's MCP Servers),
    /// so it only gets it turned on.
    NoOffSwitch,
    /// It has a pinned copy of a Skill of this name from this Library
    /// folder (see [`crate::pins`]): it keeps that copy, so the installed
    /// Skill stays off there (never two of the same name) and isn't linked.
    PinnedThere,
}

/// The outcome of an install, in parts the UI words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    /// The Project's name, when only one Project gets it.
    pub project: Option<String>,
    /// The Harnesses that get it there.
    pub gets_it: Vec<Harness>,
    /// In a Project, the picked Harnesses that get it everywhere anyway
    /// (Codex).
    pub everywhere_in: Vec<Harness>,
    pub starts_on: bool,
    /// It was asked to start on, but has high-risk Findings and the risk
    /// wasn't acknowledged, so it starts off.
    pub kept_off_for_risk: bool,
    /// Native Harnesses that weren't picked, where iskillo turns it off.
    pub turned_off_in: Vec<Harness>,
    /// How many settings files are shared with the team via git.
    pub shared_settings: usize,
}

/// Why an install couldn't be planned or made. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    #[error("there's nothing iskillo can install in what was checked")]
    NoSkill,
    #[error("what was checked has several skills ({}); pick one", .skills.join(", "))]
    ChooseASkill { skills: Vec<String> },
    #[error("what was checked has several plugins ({}); pick one", .plugins.join(", "))]
    ChooseAPlugin { plugins: Vec<String> },
    /// The MCP Server's package isn't pinned to one exact version, so what
    /// would run could change after the check (ADR 0005).
    #[error(
        "{server} doesn't name one exact version of its package{}, so iskillo can't install exactly what was checked",
        .version.as_ref().map(|v| format!(" ({v})")).unwrap_or_default()
    )]
    McpNotPinned {
        server: String,
        version: Option<String>,
    },
    #[error("iskillo can't install {server} yet: {}", .reason.words())]
    McpNotSupported {
        server: String,
        reason: crate::install_mcp::McpUnsupported,
    },
    #[error(
        "{harness} can't keep an MCP server off everywhere, so it only gets one that's turned on. Turn it on, or leave {harness} out"
    )]
    NoOffSwitch { harness: Harness },
    #[error("{harness} can't load this")]
    CantLoad { harness: Harness },
    /// A Plugin by that name is already installed where this one would go.
    #[error("{name} is already installed ({}); replacing it isn't possible yet", .at.shown)]
    AlreadyInstalled { name: String, at: ShownPath },
    #[error("there's no skill {0} in what was checked")]
    UnknownSkill(String),
    #[error("{0:?} can't be used as a folder name")]
    UnsafeName(String),
    #[error(
        "{skill}'s folder also holds other skills ({}). Codex would load those even while {skill} is off, so iskillo can't install it yet",
        .nested.join(", ")
    )]
    NestedSkills { skill: String, nested: Vec<String> },
    #[error(
        "the files changed since they were checked, so nothing was installed. Check the link again"
    )]
    CopyChanged,
    #[error(
        "this project's settings file is the one used everywhere ({file}), so {harness} can't keep the skill to this project with it"
    )]
    SameFileEverywhere { harness: Harness, file: String },
    /// A switch it would write reaches other Skills too, which AI tools know
    /// by the same names. `targets` are the AI tools as planned, so one can be
    /// left out.
    #[error(
        "installing {skill} would also {}, which know{} by the same name, so nothing was installed. Pick different AI tools, or rename one of the skills first",
        conflict_words(.conflicts),
        if same_tool(.conflicts) { "s them" } else { " them" }
    )]
    WouldChangeOthers {
        skill: String,
        conflicts: Vec<InstallConflict>,
        targets: Vec<InstallTarget>,
    },
    #[error("{name} is already in your library ({}); replacing it isn't possible yet", .folder.shown)]
    AlreadyInLibrary { name: String, folder: ShownPath },
    #[error("{harness} already has something called {name} ({}), so nothing was installed", .at.shown)]
    AlreadyInHarness {
        name: String,
        harness: Harness,
        at: ShownPath,
    },
    /// Claude Code's settings already list a Skill under the new folder's
    /// name a way iskillo never overwrites (`"name-only"` or
    /// `"user-invocable-only"`), and the install's switch would.
    #[error(
        "Claude Code's settings already list a skill called {name} as \u{201c}{}\u{201d} ({file}), a setting iskillo leaves as it is, so nothing was installed. Remove that entry with /skills in Claude Code, or install without Claude Code",
        .listing.words()
    )]
    ClaudeCodeListsTheName {
        name: String,
        listing: Listing,
        file: String,
    },
    #[error("there's no project folder {0}")]
    ProjectNotFound(String),
    #[error("{0} isn't on this computer")]
    NotOnThisComputer(Harness),
    #[error("pick at least one AI tool")]
    NothingPicked,
    /// The Project's Just-me file is tracked by git, so whatever it holds
    /// reaches the team; install Shared via git instead.
    #[error(
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    )]
    SharedThroughGit { file: String },
    #[error("{harness} can't save a project setting that way ({sharing:?})")]
    SharingNotPossible { harness: Harness, sharing: Sharing },
    #[error("couldn't read {file}: {reason}")]
    Unreadable { file: String, reason: String },
    #[error(
        "{file} changed after this install was planned, so nothing was installed. Look again and retry."
    )]
    ChangedSincePlanned { file: String },
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// Skills an install (or a bulk change) would change besides its own, in one
/// AI tool and place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallConflict {
    pub harness: Harness,
    /// Their names.
    pub skills: Vec<String>,
    /// Whether it would turn them on, rather than off.
    pub on: bool,
    /// The Project's name, when only there; `None` Everywhere.
    pub project: Option<String>,
}

fn conflict_words(conflicts: &[InstallConflict]) -> String {
    let parts: Vec<String> = conflicts
        .iter()
        .map(|conflict| {
            let place = match &conflict.project {
                Some(project) => format!(" in {project}"),
                None => String::new(),
            };
            format!(
                "turn {} {} in {}{place}",
                if conflict.on { "on" } else { "off" },
                conflict.skills.join(", "),
                conflict.harness
            )
        })
        .collect();
    match parts.as_slice() {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.concat(),
    }
}

/// Whether `conflicts` are all in one AI tool.
fn same_tool(conflicts: &[InstallConflict]) -> bool {
    conflicts.iter().all(|c| c.harness == conflicts[0].harness)
}

impl From<TurnError> for InstallError {
    fn from(error: TurnError) -> Self {
        match error {
            TurnError::SettingsUnreadable { file, reason } => {
                InstallError::Unreadable { file, reason }
            }
            TurnError::SharedThroughGit { file } => InstallError::SharedThroughGit { file },
            TurnError::SetInClaudeCode {
                item,
                listing,
                file,
            } => InstallError::ClaudeCodeListsTheName {
                name: item,
                listing,
                file,
            },
            other => InstallError::Unreadable {
                file: String::new(),
                reason: other.to_string(),
            },
        }
    }
}

impl Iskillo {
    /// Plans installing a Skill from `copy`, the files a Safety Check
    /// checked, as `choices` says. Reads only; nothing is written until
    /// [`Iskillo::install`].
    pub fn plan_install(
        &self,
        copy: &CheckedCopy,
        choices: &InstallChoices,
    ) -> Result<InstallPlan, InstallError> {
        let at = lock_time(&clock::timestamp(self.environment.clock.now()));
        let planned = self.plan_install_at(copy, choices, at)?;
        match crate::writes::outside_project(self.home(), &planned.plan) {
            Some((file, reason)) => Err(InstallError::Unreadable { file, reason }),
            None => Ok(planned),
        }
    }

    /// Installs exactly what `shown` (from [`Iskillo::plan_install`]) said:
    /// plans it again from the same choices and refuses, writing nothing,
    /// if that makes a different change (a file changed meanwhile). Returns
    /// the one Activity entry, whose Undo removes everything it added.
    pub fn install(
        &self,
        copy: &CheckedCopy,
        shown: &InstallPlan,
    ) -> Result<ActivityEntry, InstallError> {
        let writing = self.start_writing()?;
        let fresh = self.plan_install_at(copy, &shown.choices, shown.at.clone())?;
        if !fresh.plan.same_change_as(&shown.plan) {
            let file = shown
                .plan
                .files
                .iter()
                .find(|write| read_optional(&write.file.path).ok().as_ref() != Some(&write.before))
                .map(|write| write.file.shown.clone())
                .unwrap_or_else(|| shown.plan.summary.clone());
            return Err(InstallError::ChangedSincePlanned { file });
        }
        Ok(self.apply_holding(&writing, &fresh.plan)?)
    }

    fn plan_install_at(
        &self,
        copy: &CheckedCopy,
        choices: &InstallChoices,
        at: String,
    ) -> Result<InstallPlan, InstallError> {
        let report = copy.report();
        match what_to_install(copy, choices)? {
            What::Skill => {}
            What::Plugin => return self.plan_plugin_install(copy, choices, at),
            What::McpServer => return self.plan_mcp_install(copy, choices, at),
        }
        let skill = pick_skill(&report.inventory.skills, choices.skill.as_deref())?;
        let inside = skill.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let from = skill_folder(copy.path(), &skill.path);
        let source = &report.source;
        let unreadable_copy = |e: std::io::Error| InstallError::Unreadable {
            file: skill.path.clone(),
            reason: e.to_string(),
        };
        // What was checked, not what's there now (ADR 0005).
        let hash = copy
            .hash_of(inside)
            .ok_or(InstallError::CopyChanged)?
            .to_owned();
        if folders::tree_hash(&from).map_err(unreadable_copy)? != hash {
            return Err(InstallError::CopyChanged);
        }
        // Read as the inventory will read it once it's installed.
        let written_name = folder::skill_md(&from).and_then(|skill| skill.name);
        let came_in = [
            inside,
            source.subfolder.as_deref().unwrap_or(""),
            &source.repository,
        ]
        .into_iter()
        .find_map(|path| path.rsplit('/').next().filter(|last| !last.is_empty()))
        .unwrap_or_default();
        let name = folder_name(written_name.as_deref(), came_in)?;
        let display = written_name.unwrap_or_else(|| name.clone());
        let nested = folders::nested_skills(&from).map_err(unreadable_copy)?;
        if !nested.is_empty() {
            return Err(InstallError::NestedSkills {
                skill: display,
                nested,
            });
        }

        let home = self.homes();
        let library = self.shown(crate::detect::in_folder(
            &join(&home, library::FOLDER),
            &name,
        ));
        if folders::exists(&library.path) {
            return Err(InstallError::AlreadyInLibrary {
                name,
                folder: library,
            });
        }
        let project = match &choices.project {
            None => None,
            Some(folder) if folder.is_dir() => Some(self.project_folder_of(folder)),
            Some(folder) => {
                return Err(InstallError::ProjectNotFound(folder.display().to_string()));
            }
        };
        let on_machine = self.inventory(Scope::Global).harnesses;
        let picked = resolve_harnesses(&on_machine, project.is_some(), &choices.harnesses)?;
        let high_risk = high_risk(report);
        let kept_off_for_risk = choices.turn_on && high_risk && !choices.risk_acknowledged;
        let turn_on = choices.turn_on && !kept_off_for_risk;

        let item_id = format!("npx-skills:{}/{name}", source.repository);
        let item = Item {
            id: item_id.clone(),
            kind: ItemKind::Skill,
            name: display.clone(),
            description: skill.description.clone(),
            category: None,
            // Codex keys switches by the real path, which this will have.
            folder: ShownPath {
                path: folders::real_path_to_be(&library.path),
                shown: library.shown.clone(),
            },
            harnesses: Vec::new(),
            unseen: Vec::new(),
        };
        let entry = HarnessEntry {
            harness: Harness::OpenCode,
            state: State::On,
            placement: Placement::Native,
            seen_at: vec![library.clone()],
            project: None,
            listing: None,
            no_switch: None,
            library_gone: false,
        };

        let mut planned = Planned::new(display.clone(), ItemKind::Skill);
        planned.folders.push(FolderWrite::AddFolder {
            at: library.clone(),
            from: from.clone(),
            hash: hash.clone(),
        });
        planned.step(
            None,
            Change::AddToLibrary {
                item: display.clone(),
            },
            library.clone(),
            None,
            None,
        );
        let lock_file = self.shown(library::lock_path(
            &home,
            self.environment.xdg_state_home.as_deref(),
        ));
        let mut lock =
            LockWrite::read(lock_file.clone()).map_err(|reason| InstallError::Unreadable {
                file: lock_file.shown.clone(),
                reason,
            })?;
        let skill_path = match &source.subfolder {
            Some(subfolder) => format!("{subfolder}/{}", skill.path),
            None => skill.path.clone(),
        };
        lock.set_skill(
            &name,
            Some(json!({
                "source": source.repository,
                "sourceType": "github",
                "sourceUrl": format!("{}.git", source.link),
                "commit": source.commit,
                "skillPath": skill_path,
                "skillFolderHash": hash,
                "installedAt": at,
                "updatedAt": at,
            })),
        )
        .map_err(|reason| InstallError::Unreadable {
            file: lock_file.shown.clone(),
            reason,
        })?;
        planned.write(
            None,
            Change::AddToLibrary {
                item: display.clone(),
            },
            None,
            lock.into_file_write(),
        );

        // A Harness with a pinned copy from this Library folder (one left
        // by an Uninstall) keeps the copy: not picked, and never turned on.
        let pinned_in: Vec<Harness> = self
            .pinned_harnesses(&item.folder.path)
            .into_iter()
            .map(|(harness, _)| harness)
            .collect();
        let ticked = |harness: Harness| {
            picked
                .iter()
                .find(|c| c.harness == harness && !pinned_in.contains(&harness))
        };
        let mut outcome = InstallOutcome {
            project: project.as_ref().map(|p| project_name(&p.path)),
            gets_it: Vec::new(),
            everywhere_in: Vec::new(),
            starts_on: turn_on,
            kept_off_for_risk,
            turned_off_in: Vec::new(),
            shared_settings: 0,
        };
        let mut targets = Vec::new();
        for &harness in &on_machine {
            let native = self.reads_library(harness);
            let choice = ticked(harness);
            let mut notes = Vec::new();
            let pinned_here = pinned_in.contains(&harness);
            match (choice, &project) {
                (None, _) if pinned_here => notes.push(TargetNote::PinnedThere),
                (Some(_), Some(_)) if harness == Harness::Codex => {
                    outcome.everywhere_in.push(harness)
                }
                (Some(_), _) => outcome.gets_it.push(harness),
                (None, _) if native => {
                    outcome.turned_off_in.push(harness);
                    notes.push(TargetNote::TurnedOffThere);
                }
                (None, _) => {}
            }
            if project.is_some() {
                match harness {
                    Harness::Codex => notes.push(TargetNote::EverywhereOnly),
                    Harness::OpenCode => notes.push(TargetNote::NoJustMe),
                    Harness::ClaudeCode => {}
                }
            }
            targets.push(InstallTarget {
                harness,
                ticked: choice.is_some(),
                sharing: choice
                    .and_then(|c| c.sharing)
                    .or_else(|| project.as_ref().and(default_sharing(harness))),
                sharing_choices: if project.is_some() {
                    sharing_choices(harness)
                } else {
                    Vec::new()
                },
                reads_library: native,
                notes,
            });

            if !native && choice.is_none() {
                continue; // Claude Code without a link never sees it.
            }
            if !native {
                let link = self.shown(crate::detect::in_folder(
                    &home.join(description(harness).skill_folders[0]),
                    &name,
                ));
                if folders::exists(&link.path) {
                    return Err(InstallError::AlreadyInHarness {
                        name,
                        harness,
                        at: link,
                    });
                }
                planned.folders.push(FolderWrite::AddLink {
                    at: link.clone(),
                    target: library.path.clone(),
                });
                planned.step(
                    Some(harness),
                    Change::Link {
                        item: display.clone(),
                    },
                    link,
                    None,
                    None,
                );
            }
            // Everywhere, its own switch: on when picked (and turned on) and
            // not kept to one Project; off otherwise.
            let everywhere_on = match (&project, choice) {
                (_, None) => false,
                (None, Some(_)) => turn_on,
                (Some(_), Some(_)) => harness == Harness::Codex && turn_on,
            };
            let global = match harness {
                Harness::ClaudeCode => self.claude_everywhere(&name, everywhere_on)?,
                Harness::Codex => self.codex_switch(&item, everywhere_on, None)?,
                Harness::OpenCode => self.opencode_switch(&item, &entry, everywhere_on)?,
            };
            let global_text = global.doc.text();
            let global_path = global.file.path.clone();
            planned.edited(self, harness, everywhere_on, None, global)?;

            // In a Project, on there for the picked Harness.
            let (Some(project), Some(choice), true) = (&project, choice, turn_on) else {
                continue;
            };
            match harness {
                Harness::ClaudeCode => {
                    let sharing = choice.sharing.unwrap_or(Sharing::JustMe);
                    for edited in self.claude_project_on(&name, &project.path, sharing)? {
                        planned.edited(self, harness, true, Some(project.clone()), edited)?;
                    }
                }
                Harness::OpenCode => {
                    let edited = self.opencode_project_on(
                        &name,
                        &project.path,
                        (&global_path, &global_text),
                    )?;
                    planned.edited(self, harness, true, Some(project.clone()), edited)?;
                }
                Harness::Codex => {}
            }
        }
        outcome.shared_settings = planned
            .plan
            .steps
            .iter()
            .filter(|step| step.sharing == Some(Sharing::SharedViaGit))
            .map(|step| step.file.path.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let mut plan = planned.finish()?;
        let conflicts = self.others_changed(&plan.files, project.as_ref().map(|p| &*p.path), &[]);
        if !conflicts.is_empty() {
            return Err(InstallError::WouldChangeOthers {
                skill: display,
                conflicts,
                targets,
            });
        }
        plan.summary = summary(&display, &outcome);
        Ok(InstallPlan {
            kind: ItemKind::Skill,
            needs_setup: Vec::new(),
            version: None,
            choices: InstallChoices {
                skill: Some(skill.path.clone()),
                plugin: None,
                mcp_server: None,
                project: project.as_ref().map(|p| p.path.clone()),
                harnesses: Some(picked),
                turn_on,
                risk_acknowledged: choices.risk_acknowledged,
            },
            skill: display,
            item_id,
            targets,
            outcome,
            plan,
            high_risk,
            at,
        })
    }

    /// The Skills already here that `files`, written, would change the state
    /// of: every state worked out again as the inventory reads it, Everywhere,
    /// in `project`, and in each Project where it could differ from
    /// Everywhere. The Skills in `except` (an AI tool and the Skill's folder)
    /// are the change's own: an install's isn't there yet, and a switch's
    /// own Skill is meant to change.
    pub(crate) fn others_changed(
        &self,
        files: &[FileWrite],
        project: Option<&Path>,
        except: &[(Harness, &Path)],
    ) -> Vec<InstallConflict> {
        conflicts_of(&self.states_changed(files, project, except))
    }

    /// Like [`Iskillo::others_changed`], one entry per Skill it changes in
    /// the first place it does, with the keys Claude Code knows it by.
    pub(crate) fn states_changed(
        &self,
        files: &[FileWrite],
        project: Option<&Path>,
        except: &[(Harness, &Path)],
    ) -> Vec<StateChanged> {
        let mut changed: Vec<StateChanged> = Vec::new();
        let mut compare = |scope: Scope, name: Option<String>| {
            let after = self.skill_states(scope.clone(), files);
            for was in self.skill_states(scope, &[]) {
                if except.contains(&(was.harness, was.folder.as_path())) {
                    continue;
                }
                let now = after
                    .iter()
                    .find(|now| now.harness == was.harness && now.folder == was.folder);
                // How Claude Code lists it counts too: iskillo never changes
                // that for a Skill it isn't switching.
                let Some(now) =
                    now.filter(|now| now.state != was.state || now.listing != was.listing)
                else {
                    continue;
                };
                let on = now.state == State::On;
                // Each Skill is named once per AI tool, where it comes first:
                // Everywhere, or the first Project (before its worktrees).
                if changed
                    .iter()
                    .any(|c| c.harness == was.harness && c.folder == was.folder && c.on == on)
                {
                    continue;
                }
                changed.push(StateChanged {
                    harness: was.harness,
                    folder: was.folder,
                    name: was.name,
                    keys: was.keys,
                    on,
                    project: name.clone(),
                });
            }
        };
        compare(Scope::Global, None);
        for folder in self.projects_to_compare(files, project) {
            let name = project_name(&folder);
            compare(Scope::Project(folder), Some(name));
        }
        changed
    }

    /// `project`, and the Projects (then their worktrees) that have Skills of
    /// their own or read one of `files`. In the others every Skill is one
    /// that's Everywhere too, and follows it or the Project's own settings.
    fn projects_to_compare(&self, files: &[FileWrite], project: Option<&Path>) -> Vec<PathBuf> {
        let known = self.projects().projects;
        let worktrees = known.iter().flat_map(|p| &p.worktrees);
        let all = known
            .iter()
            .map(|p| &p.folder.path)
            .chain(worktrees.map(|w| &w.folder.path));
        let mut folders: Vec<PathBuf> = project.map(Path::to_path_buf).into_iter().collect();
        for folder in all {
            let own_skills = HARNESSES
                .into_iter()
                .flat_map(inventory_project::skill_folders)
                .any(|rel| join(folder, rel).is_dir());
            let mut settings = opencode::every_project_settings_file(folder);
            settings.push(self.claude_local_file(folder).path);
            settings.push(self.claude_shared_file(folder).path);
            let reads_one = || {
                settings.iter().any(|file| {
                    files
                        .iter()
                        .any(|write| folders::same_place(&write.file.path, file))
                })
            };
            if (own_skills || reads_one()) && !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
        folders
    }

    /// Every Skill's state in every Harness that sees it in `scope`, with the
    /// files in `planned` as they will be (on top of any planned before them,
    /// see [`Iskillo::planning_over`]).
    fn skill_states(&self, scope: Scope, planned: &[FileWrite]) -> Vec<SkillState> {
        let planned = self.with_planned(planned);
        let paths = self.inventory_paths(&planned);
        let inventory = inventory::build(&paths, scope);
        let listed = inventory.all_skills().flat_map(|item| {
            item.harnesses.iter().map(|entry| SkillState {
                harness: entry.harness,
                folder: item.folder.path.clone(),
                name: item.name.clone(),
                state: entry.state,
                listing: entry.listing,
                keys: match entry.harness {
                    Harness::ClaudeCode => skill_keys(entry),
                    _ => Vec::new(),
                },
            })
        });
        let deeper = inventory::opencode_deeper(&paths, &inventory)
            .into_iter()
            .map(|(folder, name, state)| SkillState {
                harness: Harness::OpenCode,
                folder,
                name,
                state,
                listing: None,
                keys: Vec::new(),
            });
        listed.chain(deeper).collect()
    }

    /// Whether `harness` reads the Library folder itself: Codex and OpenCode
    /// always, Claude Code when its own Skills folder is (linked to) the
    /// Library.
    fn reads_library(&self, harness: Harness) -> bool {
        let library = join(self.home(), library::FOLDER);
        let own = description(harness).skill_folders;
        own.contains(&library::FOLDER)
            || own
                .iter()
                .any(|rel| folders::same_place(&self.homes().join(rel), &library))
    }

    /// Claude Code's Everywhere switch, under the folder name Claude Code
    /// will know the Skill by (see [`crate::inventory::claude_code`]).
    fn claude_everywhere(&self, folder: &str, on: bool) -> Result<Edited, InstallError> {
        Ok(self.claude_code_switch(&ClaudeKeys::folder(folder), on)?)
    }

    /// `"on"` for the Skill in the Project's Just-me or shared Claude Code
    /// settings (it's off Everywhere). Shared, the Just-me file's own value for
    /// it is removed too, since it would win.
    fn claude_project_on(
        &self,
        folder: &str,
        project: &Path,
        sharing: Sharing,
    ) -> Result<Vec<Edited>, InstallError> {
        let file = match sharing {
            Sharing::JustMe => self.claude_local_file(project),
            Sharing::SharedViaGit => self.claude_shared_file(project),
        };
        let mut edited = Edited::open(file, Format::Json, Some(sharing))?;
        let unreadable = unreadable(&edited.file);
        let keys = ClaudeKeys::folder(folder);
        for key in &keys.honoured {
            let path = vec!["skillOverrides".to_owned(), key.clone()];
            let edits = edited
                .doc
                .set(&path, Some(Value::from("on")))
                .map_err(&unreadable)?;
            edited.edits.extend(edits);
        }
        let mut files = vec![edited];
        if sharing == Sharing::SharedViaGit {
            let mut local = Edited::open(
                self.claude_local_file(project),
                Format::Json,
                Some(Sharing::JustMe),
            )?;
            remove_overrides(&mut local, &keys.honoured)?;
            files.push(local);
        }
        Ok(files)
    }

    /// An `allow` rule for the Skill in the Project's OpenCode settings
    /// (Shared via git), over the global settings as this plan leaves them.
    fn opencode_project_on(
        &self,
        id: &str,
        project: &Path,
        (global_path, global_text): (&Path, &str),
    ) -> Result<Edited, InstallError> {
        let file = opencode::project_settings_file(self.home(), project);
        let unreadable = unreadable(&file);
        let mut rules = Vec::new();
        let mut globals = opencode::settings_files(&self.homes());
        if !globals.iter().any(|p| p == global_path) {
            globals.push(global_path.to_path_buf());
        }
        let others = opencode::project_settings_files(project)
            .into_iter()
            .filter(|other| *other != file.path);
        for path in globals.into_iter().chain(others) {
            // Named by the file that can't be read, not the one being written.
            let unreadable_here = crate::turn::unreadable(&self.shown(path.clone()));
            let text = if path == global_path {
                global_text.to_owned()
            } else {
                read_optional(&path)
                    .map_err(|e| unreadable_here(e.to_string()))?
                    .unwrap_or_default()
            };
            rules.extend(opencode::rules_in(
                &opencode::parse(&text).map_err(&unreadable_here)?,
            ));
        }
        let mut edited = Edited::open(file, Format::Jsonc, Some(Sharing::SharedViaGit))?;
        edited.edits = opencode::turn_skill(&edited.doc, &rules, id, true).map_err(&unreadable)?;
        Ok(edited)
    }
}

const HARNESSES: [Harness; 3] = [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode];

/// One Skill's state in one Harness.
struct SkillState {
    harness: Harness,
    folder: PathBuf,
    name: String,
    state: State,
    listing: Option<Listing>,
    /// Claude Code only: the `skillOverrides` keys it knows the Skill by.
    keys: Vec<String>,
}

/// A Skill whose state a change would change (see
/// [`Iskillo::states_changed`]).
#[derive(Debug, Clone)]
pub(crate) struct StateChanged {
    pub(crate) harness: Harness,
    pub(crate) folder: PathBuf,
    pub(crate) name: String,
    /// Claude Code only: the `skillOverrides` keys it knows the Skill by.
    pub(crate) keys: Vec<String>,
    /// Whether it would be on, rather than off.
    pub(crate) on: bool,
    /// The Project's name, when only there; `None` Everywhere.
    pub(crate) project: Option<String>,
}

/// `changed`, grouped per AI tool, way and place, Everywhere first.
pub(crate) fn conflicts_of(changed: &[StateChanged]) -> Vec<InstallConflict> {
    let mut conflicts: Vec<InstallConflict> = Vec::new();
    for c in changed {
        let group = conflicts
            .iter_mut()
            .find(|g| g.harness == c.harness && g.on == c.on && g.project == c.project);
        match group {
            Some(group) if group.skills.contains(&c.name) => {}
            Some(group) => group.skills.push(c.name.clone()),
            None => conflicts.push(InstallConflict {
                harness: c.harness,
                skills: vec![c.name.clone()],
                on: c.on,
                project: c.project.clone(),
            }),
        }
    }
    conflicts.sort_by_key(|c| (c.project.is_some(), c.harness));
    conflicts
}

/// The plan being put together.
pub(crate) struct Planned {
    item: String,
    kind: ItemKind,
    pub(crate) plan: Plan,
    pub(crate) folders: Vec<FolderWrite>,
}

impl Planned {
    pub(crate) fn new(item: String, kind: ItemKind) -> Planned {
        Planned {
            item,
            kind,
            plan: Plan::default(),
            folders: Vec::new(),
        }
    }

    /// How many settings files it writes that are shared with the team via
    /// git.
    pub(crate) fn shared_files(&self) -> usize {
        self.plan
            .steps
            .iter()
            .filter(|step| step.sharing == Some(Sharing::SharedViaGit))
            .map(|step| step.file.path.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }

    pub(crate) fn step(
        &mut self,
        harness: Option<Harness>,
        change: Change,
        file: ShownPath,
        sharing: Option<Sharing>,
        project: Option<ShownPath>,
    ) {
        self.plan.steps.push(Step {
            harness,
            change,
            file,
            sharing,
            project,
            kind: self.kind,
        });
    }

    pub(crate) fn write(
        &mut self,
        harness: Option<Harness>,
        change: Change,
        project: Option<ShownPath>,
        write: FileWrite,
    ) {
        self.step(harness, change, write.file.clone(), None, project);
        self.plan.files.push(write);
    }

    /// Adds a switch file's edits, if it has any. A Just-me value is kept out
    /// of git first (the quiet exclude line, with no step of its own), or
    /// refused when git shares the file. Taking one out leaks nothing.
    fn edited(
        &mut self,
        iskillo: &Iskillo,
        harness: Harness,
        on: bool,
        project: Option<ShownPath>,
        edited: Edited,
    ) -> Result<(), InstallError> {
        let item = self.item.clone();
        let change = if on {
            Change::TurnOn { item }
        } else {
            Change::TurnOff { item }
        };
        self.edited_as(iskillo, Some(harness), change, project, edited)
    }

    /// [`Planned::edited`], with its step saying `change`.
    pub(crate) fn edited_as(
        &mut self,
        iskillo: &Iskillo,
        harness: Option<Harness>,
        change: Change,
        project: Option<ShownPath>,
        edited: Edited,
    ) -> Result<(), InstallError> {
        if edited.edits.is_empty() {
            return Ok(());
        }
        let puts_value = edited.edits.iter().any(|edit| edit.after.is_some());
        if edited.sharing == Some(Sharing::JustMe)
            && puts_value
            && let Some(exclude) = iskillo.keep_out_of_git(&edited.file)?
        {
            self.file(exclude);
        }
        self.step(
            harness,
            change,
            edited.file.clone(),
            edited.sharing,
            project,
        );
        self.file(edited);
        Ok(())
    }

    fn file(&mut self, edited: Edited) {
        self.plan.files.push(FileWrite {
            format: edited.doc.format(),
            after: Some(edited.doc.text()),
            before: edited.before,
            edits: edited.edits,
            file: edited.file,
        });
    }

    /// The plan, unless two of its writes land in one file: a Project's
    /// settings file can be the one used everywhere (a Project that is the
    /// home folder, or whose `.claude` is linked there).
    pub(crate) fn finish(mut self) -> Result<Plan, InstallError> {
        let files = &self.plan.files;
        for (n, write) in files.iter().enumerate() {
            let same = |other: &FileWrite| folders::same_place(&other.file.path, &write.file.path);
            if files[..n].iter().any(same) {
                return Err(InstallError::SameFileEverywhere {
                    harness: self
                        .plan
                        .harness_of(&write.file.shown)
                        .unwrap_or(Harness::ClaudeCode),
                    file: write.file.shown.clone(),
                });
            }
        }
        self.plan.folders = self.folders;
        Ok(self.plan)
    }
}

/// The Skill to install: the one at path `asked`, the only one named `asked`,
/// or the only one.
fn pick_skill<'a>(
    skills: &'a [SkillEntry],
    asked: Option<&str>,
) -> Result<&'a SkillEntry, InstallError> {
    match asked {
        Some(asked) => {
            if let Some(skill) = skills.iter().find(|skill| skill.path == asked) {
                return Ok(skill);
            }
            let named: Vec<&SkillEntry> =
                skills.iter().filter(|skill| skill.name == asked).collect();
            match named.as_slice() {
                [] => Err(InstallError::UnknownSkill(asked.to_owned())),
                [only] => Ok(only),
                several => Err(InstallError::ChooseASkill {
                    skills: several.iter().map(|s| s.path.clone()).collect(),
                }),
            }
        }
        None => match skills {
            [] => Err(InstallError::NoSkill),
            [only] => Ok(only),
            several => Err(InstallError::ChooseASkill {
                skills: several.iter().map(|s| s.name.clone()).collect(),
            }),
        },
    }
}

/// The folder in the checked copy holding the `SKILL.md` at `skill_md`.
fn skill_folder(copy: &Path, skill_md: &str) -> PathBuf {
    let parts: Vec<&str> = skill_md.split('/').collect();
    parts[..parts.len() - 1]
        .iter()
        .fold(copy.to_path_buf(), |path, part| path.join(part))
}

/// The Skill's folder name in the Library: its `SKILL.md` name, or the name
/// of the folder it came in (the linked folder's or the repository's, for a
/// Skill at the top), whichever is a plain folder name on every platform.
pub(crate) fn folder_name(name: Option<&str>, came_in: &str) -> Result<String, InstallError> {
    const WINDOWS_DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let windows_device = |name: &str| {
        let stem = name.split('.').next().unwrap_or(name).to_ascii_lowercase();
        let numbered = |kind: &str| {
            stem.strip_prefix(kind)
                .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        };
        WINDOWS_DEVICES.contains(&stem.as_str()) || numbered("com") || numbered("lpt")
    };
    let safe = |name: &str| {
        !name.is_empty()
            && name.len() <= 100
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !name.ends_with('.')
            && !windows_device(name)
    };
    [name, Some(came_in)]
        .into_iter()
        .flatten()
        .find(|name| safe(name))
        .map(str::to_owned)
        .ok_or_else(|| InstallError::UnsafeName(name.unwrap_or(came_in).to_owned()))
}

fn default_sharing(harness: Harness) -> Option<Sharing> {
    match harness {
        Harness::ClaudeCode => Some(Sharing::JustMe),
        Harness::OpenCode => Some(Sharing::SharedViaGit),
        Harness::Codex => None,
    }
}

fn sharing_choices(harness: Harness) -> Vec<Sharing> {
    match harness {
        Harness::ClaudeCode => vec![Sharing::JustMe, Sharing::SharedViaGit],
        Harness::OpenCode => vec![Sharing::SharedViaGit],
        Harness::Codex => Vec::new(),
    }
}

/// The picked Harnesses, with defaults filled in and every choice checked.
fn resolve_harnesses(
    on_machine: &[Harness],
    in_project: bool,
    asked: &Option<Vec<HarnessChoice>>,
) -> Result<Vec<HarnessChoice>, InstallError> {
    let Some(asked) = asked else {
        return Ok(on_machine
            .iter()
            .filter(|&&h| !in_project || h == Harness::ClaudeCode)
            .map(|&harness| HarnessChoice {
                harness,
                sharing: if in_project {
                    default_sharing(harness)
                } else {
                    None
                },
            })
            .collect());
    };
    let mut picked: Vec<HarnessChoice> = Vec::new();
    for choice in asked {
        if !on_machine.contains(&choice.harness) {
            return Err(InstallError::NotOnThisComputer(choice.harness));
        }
        if picked.iter().any(|c| c.harness == choice.harness) {
            continue;
        }
        let sharing = if in_project {
            let sharing = choice.sharing.or(default_sharing(choice.harness));
            if let Some(asked) = choice.sharing
                && !sharing_choices(choice.harness).contains(&asked)
            {
                return Err(InstallError::SharingNotPossible {
                    harness: choice.harness,
                    sharing: asked,
                });
            }
            sharing
        } else {
            None
        };
        picked.push(HarnessChoice {
            harness: choice.harness,
            sharing,
        });
    }
    if picked.is_empty() {
        return Err(InstallError::NothingPicked);
    }
    picked.sort_by_key(|c| c.harness);
    Ok(picked)
}

/// `2026-11-25T14:03:09Z` as JavaScript's `toISOString` writes it, the way
/// `npx skills` stamps its lock: `2026-11-25T14:03:09.000Z`.
fn lock_time(timestamp: &str) -> String {
    match timestamp.strip_suffix('Z') {
        Some(rest) => format!("{rest}.000Z"),
        None => timestamp.to_owned(),
    }
}

pub(crate) fn project_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string())
}

fn list(harnesses: &[Harness]) -> String {
    let names: Vec<String> = harnesses.iter().map(|h| h.to_string()).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The outcome in plain English, for the command line and Activity.
fn summary(skill: &str, outcome: &InstallOutcome) -> String {
    let mut out = vec![format!("Install {skill}.")];
    let tools = if outcome.gets_it.len() == 3 {
        "all 3 AI tools".to_owned()
    } else {
        list(&outcome.gets_it)
    };
    match (&outcome.project, outcome.gets_it.is_empty()) {
        (Some(project), false) => out.push(format!("Only {project} gets it, in {tools}.")),
        (None, false) => out.push(format!("Every project gets it, in {tools}.")),
        _ => {}
    }
    if !outcome.everywhere_in.is_empty() {
        out.push(format!(
            "{} gets it everywhere: it has one setting for this skill, used everywhere.",
            list(&outcome.everywhere_in)
        ));
    }
    out.push(if outcome.starts_on {
        "It starts turned on.".to_owned()
    } else if outcome.kept_off_for_risk {
        "It stays off because of its high-risk findings.".to_owned()
    } else {
        "It stays off until you turn it on.".to_owned()
    });
    if !outcome.turned_off_in.is_empty() {
        let reads = if outcome.turned_off_in.len() > 1 {
            "they read"
        } else {
            "it reads"
        };
        out.push(format!(
            "{} won't use it: iskillo turns it off there, because {reads} your library.",
            list(&outcome.turned_off_in)
        ));
    }
    match outcome.shared_settings {
        0 if outcome.project.is_some() => out.push("Nothing is shared with your team.".to_owned()),
        0 => {}
        1 => out.push("1 setting is shared with your team via git.".to_owned()),
        n => out.push(format!("{n} settings are shared with your team via git.")),
    }
    out.join(" ")
}

/// What an install is for.
enum What {
    Skill,
    Plugin,
    McpServer,
}

/// What `choices` asks to install from `copy`: what they name, or else a
/// Plugin, a Skill, the MCP Server its `server.json` describes, or an
/// OpenCode Plugin, the first that what was checked has.
fn what_to_install(copy: &CheckedCopy, choices: &InstallChoices) -> Result<What, InstallError> {
    if choices.mcp_server.is_some() {
        return Ok(What::McpServer);
    }
    if choices.plugin.is_some() {
        return Ok(What::Plugin);
    }
    let inventory = &copy.report().inventory;
    if choices.skill.is_some() {
        return Ok(What::Skill);
    }
    if !inventory.plugins.is_empty() {
        return Ok(What::Plugin);
    }
    if !inventory.skills.is_empty() {
        return Ok(What::Skill);
    }
    if copy.path().join(crate::install_mcp::SERVER_JSON).is_file() {
        return Ok(What::McpServer);
    }
    if crate::install_plugin::opencode_candidate(copy).is_some() {
        return Ok(What::Plugin);
    }
    Err(InstallError::NoSkill)
}

/// Whether the Safety Check found high-risk Findings, so turning it on needs
/// the risk confirmation.
pub(crate) fn high_risk(report: &crate::SafetyReport) -> bool {
    report
        .findings
        .iter()
        .any(|finding| finding.severity == Severity::HighRisk)
}

/// The picked Harnesses for a Plugin or an MCP Server: `asked`, checked, or
/// the defaults (`default_picked` of the ones on this computer that `loads`).
/// Each gets the first of its `sharing_choices` unless it asked for another
/// of them; with none (everywhere), no sharing.
pub(crate) fn resolve_for(
    on_machine: &[Harness],
    asked: &Option<Vec<HarnessChoice>>,
    loads: impl Fn(Harness) -> bool,
    sharing_choices: impl Fn(Harness) -> Vec<Sharing>,
    default_picked: impl Fn(Harness) -> bool,
) -> Result<Vec<HarnessChoice>, InstallError> {
    let mut picked: Vec<HarnessChoice> = Vec::new();
    match asked {
        None => {
            for &harness in on_machine {
                if loads(harness) && default_picked(harness) {
                    picked.push(HarnessChoice {
                        harness,
                        sharing: sharing_choices(harness).first().copied(),
                    });
                }
            }
        }
        Some(asked) => {
            for choice in asked {
                if !on_machine.contains(&choice.harness) {
                    return Err(InstallError::NotOnThisComputer(choice.harness));
                }
                if !loads(choice.harness) {
                    return Err(InstallError::CantLoad {
                        harness: choice.harness,
                    });
                }
                if picked.iter().any(|c| c.harness == choice.harness) {
                    continue;
                }
                let offered = sharing_choices(choice.harness);
                let sharing = match choice.sharing {
                    _ if offered.is_empty() => None,
                    Some(asked) if offered.contains(&asked) => Some(asked),
                    Some(asked) => {
                        return Err(InstallError::SharingNotPossible {
                            harness: choice.harness,
                            sharing: asked,
                        });
                    }
                    None => offered.first().copied(),
                };
                picked.push(HarnessChoice {
                    harness: choice.harness,
                    sharing,
                });
            }
        }
    }
    if picked.is_empty() {
        return Err(InstallError::NothingPicked);
    }
    picked.sort_by_key(|c| c.harness);
    Ok(picked)
}

/// A Plugin's or an MCP Server's install in plain English, for the command
/// line and Activity. `variables` are the ones the user has to set.
pub(crate) fn summary_of(name: &str, outcome: &InstallOutcome, variables: &[String]) -> String {
    let mut out = vec![format!("Install {name}.")];
    let tools = list(&outcome.gets_it);
    match &outcome.project {
        Some(project) => out.push(format!("Only {project} gets it, in {tools}.")),
        None => out.push(format!("{tools} get it everywhere.")),
    }
    out.push(if outcome.starts_on {
        "It starts turned on.".to_owned()
    } else if outcome.kept_off_for_risk {
        "It stays off because of its high-risk findings.".to_owned()
    } else {
        "It stays off until you turn it on.".to_owned()
    });
    if !variables.is_empty() {
        out.push(format!(
            "It needs setup: set {} where your AI tools start.",
            variables.join(", ")
        ));
    }
    match outcome.shared_settings {
        0 if outcome.project.is_some() => out.push("Nothing is shared with your team.".to_owned()),
        0 => {}
        1 => out.push("1 setting is shared with your team via git.".to_owned()),
        n => out.push(format!("{n} settings are shared with your team via git.")),
    }
    out.join(" ")
}
