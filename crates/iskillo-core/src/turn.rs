//! Turn on / Turn off: planning a change to a Harness's own switch for one
//! Item (ADR 0002). Links and files are never touched; only the switch.
//!
//! Skills everywhere (Global scope):
//!
//! - Claude Code: `skillOverrides` in `~/.claude/settings.json`. Claude Code
//!   keys it by the Skill's folder name, never SKILL.md's `name` (evidence in
//!   [`crate::inventory::claude_code`]); an absent key means on (its docs: "A
//!   skill that is absent from `skillOverrides` is treated as `"on"`"). So
//!   turning off writes `"off"` under the folder name and turning on removes
//!   the key rather than writing `"on"`, which leaves the file as it was
//!   before the Skill was ever turned off. Turning on also removes an `"off"`
//!   under SKILL.md's name, which Claude Code ignores but an earlier iskillo
//!   wrote.
//! - OpenCode: a `deny` permission rule in `opencode.jsonc` (see
//!   [`crate::opencode`]), keyed by the Skill's folder name.
//! - Codex: `[[skills.config]]` entries in `~/.codex/config.toml`, keyed by
//!   the real path of the Skill's `SKILL.md` (see [`Iskillo::codex_switch`]).
//!   Codex's docs say "Restart Codex after changing the configuration"; the
//!   UI says so after the change.
//!
//! Skills in a Project (see [`crate::inventory::project`] for the sources),
//! Just me by default where the Harness has it (ADR 0006):
//!
//! - Claude Code: `skillOverrides` in the Project's
//!   `.claude/settings.local.json` (Just me) or `.claude/settings.json`
//!   (Shared via git, when asked for). A value is written only where it
//!   differs from what the files under it give; otherwise the key is removed,
//!   so turning a Skill off and on again leaves the files as they were. When
//!   the Just-me file is at the repository root, the Skill's value in the
//!   older one beside the Project goes too, and the plan says the change
//!   applies to all of the repository.
//! - Codex: only a Skill Codex sees nowhere but the Project's own
//!   `.agents/skills`, whose real files are in the Project and that no other
//!   known Project links to, with a path rule (keyed by the real `SKILL.md`)
//!   in the user's `config.toml` (Just me). Codex can't switch a Skill it
//!   sees everywhere for one Project.
//! - OpenCode: a permission rule in the Project's `opencode.json(c)`, always
//!   Shared via git: OpenCode has no Just-me Project setting.
//!
//! A Project change that would write a Shared-via-git file is planned only
//! when the caller chose Shared via git ([`Iskillo::plan_turn_as`],
//! [`Iskillo::plan_use_everywhere_shared`]); otherwise it's refused as
//! [`TurnError::SharedNotChosen`] (ADR 0006): adding or removing a team
//! setting both change teammates' setup. A
//! plan that would edit no file is refused as [`TurnError::NothingToChange`].
//!
//! "Use Everywhere setting" ([`Iskillo::plan_use_everywhere`]) removes the
//! Project's own setting for a Skill, in every file that has one.

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{description, join, shown_from_home};
use crate::git_ignore::KeepOut;
use crate::inventory::claude_code::listing_of;
use crate::inventory::claude_code::skill_keys;
use crate::inventory::project::{self, off_under_all, skill_overrides};
use crate::inventory::{
    HarnessEntry, Item, ItemKind, Listing, NotPossible, Placement, ProjectSwitch, Scope, State,
    codex,
};
use crate::opencode;
use crate::plan::{Change, FileWrite, Plan, PlanNote, Sharing, Step};
use crate::writes::read_optional;
use crate::{Harness, Inventory, Iskillo, ShownPath};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The key in Claude Code's settings that turns Skills off.
const SKILL_OVERRIDES: &str = "skillOverrides";
const OFF: &str = "off";
const ON: &str = "on";

/// Why a Turn on / Turn off couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TurnError {
    #[error("there's no skill {0}")]
    NotFound(String),
    #[error("{harness} doesn't load {item}")]
    NotSeenBy { item: String, harness: Harness },
    #[error("{item} is managed elsewhere (it comes with a plugin, which turns it on and off)")]
    ManagedElsewhere { item: String },
    #[error("{item} is already {} in {harness}", if *.on { "on" } else { "off" })]
    AlreadyThere {
        item: String,
        harness: Harness,
        on: bool,
    },
    #[error("turning skills on and off in {0} isn't supported yet")]
    NotSupportedYet(Harness),
    #[error("couldn't read {file}: {reason}")]
    SettingsUnreadable { file: String, reason: String },
    /// The setting the switch would change takes its value from `{env:…}`,
    /// which only OpenCode fills in: iskillo leaves it alone. The file was
    /// read fine.
    #[error(
        "{file} takes this setting from {{env:…}}, which only OpenCode fills in, so iskillo left it alone. Nothing was written. Change it in the file yourself."
    )]
    ValueFromEnv { file: String },
    /// The plan would leave every file as it is: the setting that decides is
    /// one this switch doesn't write. Refused rather than reporting a change
    /// that wasn't made; a bulk change skips such an Item.
    #[error(
        "turning {item} {} in {harness} would change no file iskillo writes, so nothing was written",
        on_off(*.on)
    )]
    NothingToChange {
        item: String,
        harness: Harness,
        on: bool,
    },
    /// The change would be saved in `file`, which the Project shares with
    /// the team through git, and the user didn't choose Shared via git.
    #[error(
        "{harness} saves this project setting in {file}, which is shared through git, so teammates would get it too. Nothing was written."
    )]
    SharedNotChosen { harness: Harness, file: String },
    #[error(
        "{harness} can't turn {item} on or off for one project: its skill switches apply everywhere"
    )]
    NotForOneProject { item: String, harness: Harness },
    /// Another known Project loads the Skill from the same folder, and
    /// `harness`'s setting for it is keyed by that folder, so it would reach
    /// `project` too.
    #[error(
        "{harness} also loads {item} in {project} from the same folder, and its setting is kept by folder, so it can't be turned on or off for one project only"
    )]
    AlsoInProject {
        item: String,
        harness: Harness,
        project: String,
    },
    #[error("{harness} can't save a project setting {}", sharing_words(*.sharing))]
    SharingNotPossible { harness: Harness, sharing: Sharing },
    #[error("{item} already follows the Everywhere setting in {harness} here")]
    NotSetHere { item: String, harness: Harness },
    #[error("only a project has its own settings to drop; everywhere is the Everywhere setting")]
    NotInAProject,
    /// The Project's Just-me file is tracked by git, so whatever it holds
    /// reaches the team. Saving Shared via git is the honest alternative.
    #[error(
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    )]
    SharedThroughGit { file: String },
    #[error(
        "{harness} reads {item}'s folder name as a pattern for other skills too, so it can't be turned on or off on its own; rename the folder first"
    )]
    NameIsAPattern { item: String, harness: Harness },
    #[error("that would also turn off {} in {harness}", .skills.join(", "))]
    WouldAlsoTurnOff {
        harness: Harness,
        skills: Vec<String>,
    },
    /// The setting `harness` would get for `item` is also how it knows
    /// `others` (Claude Code: their folder names match), so it can't switch
    /// `item` alone.
    #[error(
        "{harness} knows {} by the same name as {item}, so turning {item} {} would turn {} {} too. Nothing was written. Rename one of the skill folders first.",
        .others.join(", "),
        on_off(*.on),
        if .others.len() == 1 { "it" } else { "them" },
        on_off(*.on)
    )]
    SameNameAsOthers {
        item: String,
        harness: Harness,
        on: bool,
        others: Vec<String>,
    },
    /// `file` lists `item` a way iskillo never writes (Claude Code's
    /// `"name-only"` or `"user-invocable-only"`), and the switch would
    /// overwrite or remove that.
    #[error(
        "{item} is set to \u{201c}{}\u{201d} in {file}, a Claude Code setting iskillo doesn't change, so it was left as it is. Change it with /skills in Claude Code.",
        .listing.words()
    )]
    SetInClaudeCode {
        item: String,
        listing: Listing,
        file: String,
    },
    /// The organization's managed settings decide, over every other file.
    #[error(
        "your organization's settings decide whether {item} is on in {harness}, so it can't be changed here"
    )]
    SetByOrganization { item: String, harness: Harness },
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn sharing_words(sharing: Sharing) -> &'static str {
    match sharing {
        Sharing::JustMe => "just for you (it has no Just me setting for a project)",
        Sharing::SharedViaGit => "shared via git",
    }
}

/// The edits to one settings file, worked out but not written.
pub(crate) struct Edited {
    pub(crate) file: ShownPath,
    pub(crate) before: Option<String>,
    pub(crate) doc: ConfigDoc,
    pub(crate) edits: Vec<KeyEdit>,
    /// Who it reaches, for a Project setting.
    pub(crate) sharing: Option<Sharing>,
    /// A supporting write the plan's steps don't show (git's exclude list,
    /// keeping a Just-me file out of git). It's still in the plan's files,
    /// Activity and Undo.
    pub(crate) quiet: bool,
}

impl Edited {
    pub(crate) fn open(
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
    ) -> Result<Edited, TurnError> {
        let before = read_optional(&file.path).map_err(|e| unreadable(&file)(e.to_string()))?;
        Edited::from_text(file, format, sharing, before)
    }

    /// `file`, whose text is `before` (`None`: it isn't there), opened for
    /// editing.
    fn from_text(
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
        before: Option<String>,
    ) -> Result<Edited, TurnError> {
        let unreadable = unreadable(&file);
        let doc = ConfigDoc::parse(format, before.as_deref()).map_err(&unreadable)?;
        Ok(Edited {
            file,
            before,
            doc,
            edits: Vec::new(),
            sharing,
            quiet: false,
        })
    }
}

impl Iskillo {
    /// Plans turning the Skill `skill` (its inventory id or its name) on or
    /// off for `harness` in `scope`. In a Project it saves the way that
    /// Harness saves by default: Just me where it can. Reads only; apply the
    /// plan with [`Iskillo::apply`].
    pub fn plan_turn(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
    ) -> Result<Plan, TurnError> {
        self.plan_turn_with(skill, harness, scope, on, None, Others::Refuse)
    }

    /// Like [`Iskillo::plan_turn`] in a Project, saving as `sharing` (Just me
    /// or Shared via git). Refused when the Harness can't save that way
    /// there. Everywhere, `sharing` doesn't apply and is ignored.
    pub fn plan_turn_as(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        sharing: Sharing,
    ) -> Result<Plan, TurnError> {
        self.plan_turn_with(skill, harness, scope, on, Some(sharing), Others::Refuse)
    }

    /// `plan`, unless one of its files is a Project's file that leads
    /// outside the Project (see [`crate::read::Fence`]).
    fn inside_projects(&self, plan: Plan) -> Result<Plan, TurnError> {
        match crate::writes::outside_project(self.home(), &plan) {
            Some((file, reason)) => Err(TurnError::SettingsUnreadable { file, reason }),
            None => Ok(plan),
        }
    }

    /// Plans a switch (see [`Iskillo::plan_turn`]). With [`Others::Later`],
    /// a Claude Code change that would also switch other Skills isn't refused
    /// here: the caller checks the whole change it's part of (bulk). A plan
    /// that would write through a link leading out of the Project is refused
    /// here, so each Skill of a bulk change gets that refusal too (#58).
    pub(crate) fn plan_turn_with(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        chosen: Option<Sharing>,
        others: Others,
    ) -> Result<Plan, TurnError> {
        self.plan_turn_unfenced(skill, harness, scope, on, chosen, others)
            .and_then(|plan| self.inside_projects(plan))
    }

    /// [`Iskillo::plan_turn_with`], before the Project fence is checked.
    fn plan_turn_unfenced(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        chosen: Option<Sharing>,
        others: Others,
    ) -> Result<Plan, TurnError> {
        let inventory = self.turn_inventory(&scope);
        let (item, entry) = find(&inventory, skill, harness)?;
        if (entry.state == State::On) == on {
            return Err(TurnError::AlreadyThere {
                item: item.name.clone(),
                harness,
                on,
            });
        }
        let change = if on {
            Change::TurnOn {
                item: item.name.clone(),
            }
        } else {
            Change::TurnOff {
                item: item.name.clone(),
            }
        };
        let turn = if on { "on" } else { "off" };

        let Scope::Project(folder) = &scope else {
            let edited = match harness {
                Harness::ClaudeCode => self.claude_code_switch(&ClaudeKeys::of(item, entry), on)?,
                Harness::OpenCode => self.opencode_switch(item, entry, on)?,
                Harness::Codex => self.codex_switch(item, on, None)?,
            };
            // The same setting can cover other Skills (two under one name or
            // folder name): they're part of the change, so the plan says so.
            let also: Vec<Step> = self
                .reached(&inventory, harness, &edited)?
                .into_iter()
                .filter(|reached| reached.id != item.id)
                .map(|reached| {
                    let item = reached.name.clone();
                    Step {
                        harness: Some(harness),
                        change: match change {
                            Change::TurnOn { .. } => Change::TurnOn { item },
                            _ => Change::TurnOff { item },
                        },
                        file: edited.file.clone(),
                        sharing: None,
                        project: None,
                        kind: ItemKind::Skill,
                    }
                })
                .collect();
            let mut plan = plan(
                format!("Turn {turn} {} in {harness} everywhere.", item.name),
                harness,
                change,
                None,
                vec![edited],
            );
            plan.steps.extend(also);
            self.changes_something(&plan, item, harness, on)?;
            if harness == Harness::ClaudeCode {
                self.claude_code_alone(&mut plan, None, item, entry, on, others)?;
            }
            return Ok(plan);
        };

        let project = self.project_folder_of(folder);
        let setting = entry
            .project
            .as_ref()
            .expect("every switchable entry has a project setting in a project");
        let sharing = match &setting.switch {
            // Planned all the same, for the refusal that names the file.
            ProjectSwitch::NotPossible {
                reason: NotPossible::ClaudeCodeListing,
            } => chosen.unwrap_or(Sharing::JustMe),
            ProjectSwitch::NotPossible { .. } => {
                return Err(TurnError::NotForOneProject {
                    item: item.name.clone(),
                    harness,
                });
            }
            ProjectSwitch::Saves {
                sharing: default,
                choices,
            } => {
                let sharing = chosen.unwrap_or(*default);
                if !choices.contains(&sharing) {
                    if harness == Harness::ClaudeCode {
                        // Claude Code offers both but for a value iskillo
                        // never overwrites: say which.
                        self.claude_code_project_switch(item, entry, &project, on, sharing)?;
                    }
                    return Err(TurnError::SharingNotPossible { harness, sharing });
                }
                sharing
            }
        };
        let edited = match harness {
            Harness::ClaudeCode => {
                self.claude_code_project_switch(item, entry, &project, on, sharing)?
            }
            Harness::Codex => {
                self.codex_for_one_project(item, &project.path)?;
                vec![self.codex_switch(item, on, Some(Sharing::JustMe))?]
            }
            Harness::OpenCode => vec![self.opencode_project_switch(item, entry, &project, on)?],
        };
        // Where it was saved, from the files it writes: saving shared can
        // come down to removing a Just-me value alone.
        let shared = edited
            .iter()
            .any(|e| !e.quiet && !e.edits.is_empty() && e.sharing == Some(Sharing::SharedViaGit));
        let how = if shared || sharing == Sharing::SharedViaGit && harness != Harness::ClaudeCode {
            "shared via git"
        } else {
            "just for you"
        };
        let folder = project.path.clone();
        let mut plan = plan(
            format!(
                "Turn {turn} {} in {harness} in {}, {how}.",
                item.name,
                project_name(&project.path)
            ),
            harness,
            change,
            Some(project),
            edited,
        );
        self.changes_something(&plan, item, harness, on)?;
        if chosen.is_none() {
            shared_chosen(&plan, harness)?;
        }
        if harness == Harness::ClaudeCode {
            self.claude_code_alone(&mut plan, Some(&folder), item, entry, on, others)?;
            self.note_repository(&mut plan, &folder);
        }
        Ok(plan)
    }

    /// Refuses a Codex setting for the Skill `item` in `project` when another
    /// Project iskillo knows (or a worktree) loads it from the same folder:
    /// Codex keys the setting by that folder, so it would reach both.
    fn codex_for_one_project(&self, item: &Item, project: &Path) -> Result<(), TurnError> {
        let canonical =
            |path: &Path| dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let real = canonical(&item.folder.path);
        let here = canonical(project);
        for known in self.projects().projects {
            let places = std::iter::once((known.name, known.folder.path)).chain(
                known
                    .worktrees
                    .into_iter()
                    .map(|worktree| (worktree.name, worktree.folder.path)),
            );
            for (name, place) in places {
                if canonical(&place) == here {
                    continue;
                }
                let folder = join(&place, ".agents/skills");
                let follows = std::fs::read_dir(&folder)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|entry| canonical(&entry.path()) == real);
                if follows {
                    return Err(TurnError::AlsoInProject {
                        item: item.name.clone(),
                        harness: Harness::Codex,
                        project: name,
                    });
                }
            }
        }
        Ok(())
    }

    /// When `plan` edits Claude Code's Just-me file at the root of `project`'s
    /// git repository rather than in the Project itself (a subfolder Project,
    /// or a worktree, whose file is the main checkout's): says that it
    /// applies to all of that repository, in a note and in the summary.
    pub(crate) fn note_repository(&self, plan: &mut Plan, project: &Path) {
        let root = project::claude_local_settings(self.home(), project, self.platform());
        if root == project::claude_beside_settings(project)
            || !plan
                .files
                .iter()
                .any(|write| write.file.path == root && !write.edits.is_empty())
        {
            return;
        }
        let repository = root
            .parent()
            .and_then(Path::parent)
            .map(project_name)
            .unwrap_or_default();
        let summary = plan.summary.trim_end_matches('.');
        plan.summary = format!("{summary}; this applies to all of {repository}.");
        plan.notes.push(PlanNote::AppliesToRepository {
            harness: Harness::ClaudeCode,
            repository,
            file: self.shown(root),
        });
    }

    /// Refuses a Claude Code change to `item` that would also switch another
    /// Skill, Everywhere or in a Project: Claude Code knows Skills by their
    /// folder names, so two Skills it loads from folders named alike share a
    /// key. Worked out like an install's (see [`Iskillo::others_changed`]):
    /// every state again, with the plan's files as they'll be.
    /// Also notes each leftover key it removes (see [`ClaudeKeys::leftover`]):
    /// Claude Code would read it for Skills iskillo doesn't see too. With
    /// [`Others::Later`] it only notes.
    fn claude_code_alone(
        &self,
        plan: &mut Plan,
        project: Option<&Path>,
        item: &Item,
        entry: &HarnessEntry,
        on: bool,
        check: Others,
    ) -> Result<(), TurnError> {
        let others = match check {
            Others::Refuse => {
                self.claude_code_others(&plan.files, project, &[item.folder.path.as_path()])
            }
            Others::RefuseBut(also) => {
                let mut own = vec![item.folder.path.as_path()];
                own.extend(also.iter().map(PathBuf::as_path));
                self.claude_code_others(&plan.files, project, &own)
            }
            Others::Later => Vec::new(),
        };
        if !others.is_empty() {
            return Err(TurnError::SameNameAsOthers {
                item: item.name.clone(),
                harness: Harness::ClaudeCode,
                on,
                others,
            });
        }
        let keys = ClaudeKeys::of(item, entry);
        let mut removed: Vec<String> = Vec::new();
        for edit in plan.files.iter().flat_map(|file| &file.edits) {
            if let [top, key] = edit.path.as_slice()
                && top == SKILL_OVERRIDES
                && edit.after.is_none()
                && keys.leftover.contains(key)
                && !removed.contains(key)
            {
                removed.push(key.clone());
            }
        }
        plan.notes
            .extend(removed.into_iter().map(|key| PlanNote::MayReachUnseen {
                harness: Harness::ClaudeCode,
                key,
            }));
        Ok(())
    }

    /// The names of the Skills besides those in `own` (by folder) whose
    /// Claude Code state `files` would change.
    pub(crate) fn claude_code_others(
        &self,
        files: &[FileWrite],
        project: Option<&Path>,
        own: &[&Path],
    ) -> Vec<String> {
        let except: Vec<(Harness, &Path)> = own
            .iter()
            .map(|folder| (Harness::ClaudeCode, *folder))
            .collect();
        let mut others: Vec<String> = Vec::new();
        for conflict in self.others_changed(files, project, &except) {
            if conflict.harness != Harness::ClaudeCode {
                continue;
            }
            for skill in conflict.skills {
                if !others.contains(&skill) {
                    others.push(skill);
                }
            }
        }
        others
    }

    /// Plans "Use Everywhere setting": removes the Project's own setting for
    /// the Skill `skill` in `harness`, in every file that has one, so it
    /// follows the Everywhere setting there again. Refused at Global scope
    /// and when the Project has no setting of its own for it. Reads only.
    pub fn plan_use_everywhere(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
    ) -> Result<Plan, TurnError> {
        self.plan_use_everywhere_with(skill, harness, scope, false)
    }

    /// Like [`Iskillo::plan_use_everywhere`], when the user chose to change
    /// the Project's Shared-via-git files too: taking a setting out of one
    /// changes teammates' setup, so [`Iskillo::plan_use_everywhere`] refuses
    /// that as [`TurnError::SharedNotChosen`].
    pub fn plan_use_everywhere_shared(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
    ) -> Result<Plan, TurnError> {
        self.plan_use_everywhere_with(skill, harness, scope, true)
    }

    fn plan_use_everywhere_with(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        shared_ok: bool,
    ) -> Result<Plan, TurnError> {
        let Scope::Project(folder) = &scope else {
            return Err(TurnError::NotInAProject);
        };
        let inventory = self.inventory(scope.clone());
        let (item, entry) = find(&inventory, skill, harness)?;
        let not_set = || TurnError::NotSetHere {
            item: item.name.clone(),
            harness,
        };
        if entry.project.as_ref().and_then(|s| s.set_here).is_none() {
            return Err(not_set());
        }
        let project = self.project_folder_of(folder);
        let mut edited = match harness {
            Harness::ClaudeCode => {
                // The Skill's own keys, whatever they hold (the user asked
                // to drop the Project's own setting, a listing included), and
                // leftover ones only where iskillo wrote them.
                let keys = ClaudeKeys::of(item, entry);
                let mut files = Vec::new();
                let beside = self.claude_beside_file(&project.path);
                for (file, sharing) in [
                    (self.claude_local_file(&project.path), Sharing::JustMe),
                    (
                        self.claude_shared_file(&project.path),
                        Sharing::SharedViaGit,
                    ),
                ]
                .into_iter()
                .chain(beside.map(|file| (file, Sharing::JustMe)))
                {
                    let mut edited = self.open_edited(file, Format::Json, Some(sharing))?;
                    let mut ours = keys.honoured.clone();
                    ours.extend(leftovers_written(&edited, &keys));
                    remove_overrides(&mut edited, &ours)?;
                    files.push(edited);
                }
                files
            }
            Harness::Codex => {
                self.codex_for_one_project(item, &project.path)?;
                let mut edited =
                    self.open_edited(self.codex_file(), Format::Toml, Some(Sharing::JustMe))?;
                drop_codex_path_rules(&mut edited, item, false)?;
                vec![edited]
            }
            Harness::OpenCode => {
                let id = opencode_switch_id(item, entry)?;
                let mut files = Vec::new();
                for path in opencode::project_settings_files(&project.path) {
                    let file = self.shown(path);
                    let mut edited =
                        self.open_edited(file, Format::Jsonc, Some(Sharing::SharedViaGit))?;
                    let unreadable = unreadable(&edited.file);
                    edited.edits =
                        opencode::drop_skill_rules(&edited.doc, &id).map_err(&unreadable)?;
                    files.push(edited);
                }
                files
            }
        };
        edited.retain(|e| !e.edits.is_empty());
        if edited.is_empty() {
            return Err(not_set());
        }
        let folder = project.path.clone();
        let mut plan = plan(
            format!(
                "Use the Everywhere setting for {} in {harness} in {}.",
                item.name,
                project_name(&project.path)
            ),
            harness,
            Change::UseEverywhere {
                item: item.name.clone(),
            },
            Some(project),
            edited,
        );
        if !shared_ok {
            shared_chosen(&plan, harness)?;
        }
        if harness == Harness::ClaudeCode {
            let on = entry.project.as_ref().map(|s| s.everywhere) == Some(State::On);
            self.claude_code_alone(&mut plan, Some(&folder), item, entry, on, Others::Refuse)?;
            self.note_repository(&mut plan, &folder);
        }
        Ok(plan)
    }

    /// A settings file opened for editing, as the change being planned
    /// leaves it (see [`Iskillo::planning_over`]).
    pub(crate) fn open_edited(
        &self,
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
    ) -> Result<Edited, TurnError> {
        let before = self
            .read_planned(&file.path)
            .map_err(|e| unreadable(&file)(e.to_string()))?;
        Edited::from_text(file, format, sharing, before)
    }

    pub(crate) fn shown(&self, path: PathBuf) -> ShownPath {
        ShownPath {
            shown: shown_from_home(self.home(), &path),
            path,
        }
    }

    pub(crate) fn project_folder_of(&self, folder: &Path) -> ShownPath {
        let folder = dunce::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        self.shown(folder)
    }

    pub(crate) fn claude_local_file(&self, project: &Path) -> ShownPath {
        self.shown(project::claude_local_settings(
            self.home(),
            project,
            self.platform(),
        ))
    }

    pub(crate) fn claude_shared_file(&self, project: &Path) -> ShownPath {
        self.shown(project::claude_shared_settings(project))
    }

    /// The older Just-me file beside the Project's `.claude/settings.json`,
    /// when Claude Code keeps the current one elsewhere (at the repository
    /// root): it still reads that one, under the root's.
    pub(crate) fn claude_beside_file(&self, project: &Path) -> Option<ShownPath> {
        let beside = project::claude_beside_settings(project);
        (self.claude_local_file(project).path != beside).then(|| self.shown(beside))
    }

    pub(crate) fn codex_file(&self) -> ShownPath {
        self.shown(
            self.homes()
                .join(description(Harness::Codex).skill_switches),
        )
    }

    /// `skillOverrides` in Claude Code's settings.
    pub(crate) fn claude_code_switch(
        &self,
        keys: &ClaudeKeys,
        on: bool,
    ) -> Result<Edited, TurnError> {
        let mut edited = self.claude_code_file()?;
        claude_code_switch_into(&mut edited, keys, on)?;
        Ok(edited)
    }

    /// Claude Code's own settings file, opened for editing.
    fn claude_code_file(&self) -> Result<Edited, TurnError> {
        let path = join(self.home(), description(Harness::ClaudeCode).skill_switches);
        self.open_edited(self.shown(path), Format::Json, None)
    }

    /// `skillOverrides` in a Project's Claude Code settings: the Just-me file,
    /// or the shared one (then the Just-me file's own value for the Skill,
    /// which would win over it, is removed too). Either way the Skill's value
    /// in the older Just-me file beside the Project (see
    /// [`Iskillo::claude_beside_file`]) goes: it's this user's own setting
    /// for the Project, saved where an older Claude Code saved it, and left
    /// there it could decide the Skill's state instead of the change.
    fn claude_code_project_switch(
        &self,
        item: &Item,
        entry: &HarnessEntry,
        project: &ShownPath,
        on: bool,
        sharing: Sharing,
    ) -> Result<Vec<Edited>, TurnError> {
        let keys = ClaudeKeys::of(item, entry);
        let user_path = join(self.home(), description(Harness::ClaudeCode).skill_switches);
        let user = self.read_overrides(&self.shown(user_path))?;
        let mut local = self.open_edited(
            self.claude_local_file(&project.path),
            Format::Json,
            Some(Sharing::JustMe),
        )?;
        let mut shared = self.open_edited(
            self.claude_shared_file(&project.path),
            Format::Json,
            Some(Sharing::SharedViaGit),
        )?;
        let shared_overrides = skill_overrides(Some(&doc_value(&shared)?));
        let wanted = if on { State::On } else { State::Off };
        let mut beside = match self.claude_beside_file(&project.path) {
            // As the change being planned leaves it: a bulk change can
            // edit it for an earlier Skill too.
            Some(file) => Some(self.open_edited(file, Format::Json, Some(Sharing::JustMe))?),
            None => None,
        };
        if let Some(beside) = &mut beside {
            keep_listing(beside, &keys)?;
            let mut ours = keys.honoured.clone();
            ours.extend(leftovers_written(beside, &keys));
            remove_overrides(beside, &ours)?;
        }
        match sharing {
            Sharing::JustMe => {
                let below = off_under_all(&[&shared_overrides, &user], &keys.honoured);
                set_override(&mut local, &keys, wanted, below)?;
                let mut files = Vec::new();
                if !local.edits.is_empty() {
                    files.extend(self.keep_out_of_git(&local.file)?);
                }
                files.push(local);
                files.extend(beside);
                Ok(files)
            }
            Sharing::SharedViaGit => {
                let below = off_under_all(&[&user], &keys.honoured);
                set_override(&mut shared, &keys, wanted, below)?;
                keep_listing(&local, &keys)?;
                let mut ours = keys.honoured.clone();
                ours.extend(leftovers_written(&local, &keys));
                remove_overrides(&mut local, &ours)?;
                Ok([shared, local]
                    .into_iter()
                    .chain(beside)
                    .filter(|e| !e.edits.is_empty())
                    .collect())
            }
        }
    }

    /// Before a Just-me write to `file`: when git would offer to commit it,
    /// the edit to the repo's `info/exclude` that stops that (written first,
    /// so the file is never offered). Refused when git already tracks it:
    /// then it's shared with the team. See [`crate::git_ignore`].
    pub(crate) fn keep_out_of_git(&self, file: &ShownPath) -> Result<Option<Edited>, TurnError> {
        let keep_out = self
            .just_me_in_git(&file.path)
            .map_err(|(file, reason)| unreadable(&file)(reason))?;
        match keep_out {
            KeepOut::Nothing => Ok(None),
            KeepOut::SharedThroughGit => Err(TurnError::SharedThroughGit {
                file: file.shown.clone(),
            }),
            KeepOut::Exclude {
                file,
                before,
                doc,
                edit,
            } => Ok(Some(Edited {
                file,
                before,
                doc: *doc,
                edits: vec![edit],
                sharing: None,
                quiet: true,
            })),
        }
    }

    fn read_overrides(&self, file: &ShownPath) -> Result<Map<String, Value>, TurnError> {
        let edited = self.open_edited(file.clone(), Format::Json, None)?;
        Ok(skill_overrides(Some(&doc_value(&edited)?)))
    }

    /// A permission rule in OpenCode's settings, for the Skill's id: the
    /// folder name OpenCode loads it from (its first path).
    pub(crate) fn opencode_switch(
        &self,
        item: &Item,
        entry: &HarnessEntry,
        on: bool,
    ) -> Result<Edited, TurnError> {
        let (mut edited, others) = self.opencode_file()?;
        opencode_rule_into(&mut edited, &others, item, entry, on)?;
        Ok(edited)
    }

    /// OpenCode's own settings file, opened for editing, with the rules its
    /// other settings files hold (OpenCode reads them all).
    fn opencode_file(&self) -> Result<(Edited, Vec<opencode::Rule>), TurnError> {
        let home = &self.homes();
        let file = opencode::settings_file(home);
        let others: Vec<PathBuf> = opencode::settings_files(home)
            .into_iter()
            .filter(|other| *other != file.path)
            .collect();
        let rules = self.rules_in_files(&others)?;
        Ok((self.open_edited(file, Format::Jsonc, None)?, rules))
    }

    /// The OpenCode permission rules in `others`, read to plan a change to
    /// another settings file.
    fn rules_in_files(&self, others: &[PathBuf]) -> Result<Vec<opencode::Rule>, TurnError> {
        let mut rules = Vec::new();
        for other in others {
            // Named by the file that can't be read, not the one being written.
            let unreadable = unreadable(&self.shown(other.clone()));
            let text = self
                .read_planned(other)
                .map_err(|e| unreadable(e.to_string()))?
                .unwrap_or_default();
            rules.extend(opencode::rules_in(
                &opencode::parse(&text).map_err(&unreadable)?,
            ));
        }
        Ok(rules)
    }

    /// A permission rule in the Project's OpenCode settings: the last of its
    /// files, read after the global ones and the Project's others.
    fn opencode_project_switch(
        &self,
        item: &Item,
        entry: &HarnessEntry,
        project: &ShownPath,
        on: bool,
    ) -> Result<Edited, TurnError> {
        let file = opencode::project_settings_file(self.home(), &project.path);
        let mut others = opencode::settings_files(&self.homes());
        others.extend(
            opencode::project_settings_files(&project.path)
                .into_iter()
                .filter(|other| *other != file.path),
        );
        self.opencode_rule(file, &others, item, entry, on)
    }

    fn opencode_rule(
        &self,
        file: ShownPath,
        others: &[PathBuf],
        item: &Item,
        entry: &HarnessEntry,
        on: bool,
    ) -> Result<Edited, TurnError> {
        // Rules in the other settings files count too: OpenCode reads them all.
        let rules = self.rules_in_files(others)?;
        let mut edited = self.open_edited(file, Format::Jsonc, Some(Sharing::SharedViaGit))?;
        opencode_rule_into(&mut edited, &rules, item, entry, on)?;
        Ok(edited)
    }

    /// `[[skills.config]]` in Codex's `config.toml`.
    ///
    /// Like Codex's own editor (`set_skill_config` in
    /// `codex-rs/core/src/config/edit.rs`), rules are keyed by the real path
    /// of the Skill's `SKILL.md`: turning off drops any path rule for it and
    /// appends `enabled = false`; turning on drops its `enabled = false` path
    /// rules, and appends `enabled = true` only if a `name` rule would still
    /// turn it off (the last matching rule wins; a name rule may also cover
    /// other Skills, so it stays).
    pub(crate) fn codex_switch(
        &self,
        item: &Item,
        on: bool,
        sharing: Option<Sharing>,
    ) -> Result<Edited, TurnError> {
        let mut edited = self.open_edited(self.codex_file(), Format::Toml, sharing)?;
        codex_switch_into(&mut edited, item, on)?;
        Ok(edited)
    }

    /// Plans turning every Skill in `turns` (an Item and a Harness that sees
    /// it, by inventory id) off everywhere, as one change: each Harness's
    /// settings file is opened once and gets every one of its Skills, so the
    /// whole change has one Activity entry and one Undo. Refused when it
    /// would turn off any other Skill in `inventory` too. Reads only.
    pub(crate) fn plan_turn_off_all(
        &self,
        inventory: &Inventory,
        turns: &[(String, Harness)],
        summary: String,
    ) -> Result<Plan, TurnError> {
        let mut steps = Vec::new();
        let mut files: Vec<(Harness, Edited)> = Vec::new();
        let mut opencode_rules = Vec::new();
        for (skill, harness) in turns {
            let (item, entry) = find(inventory, skill, *harness)?;
            if entry.state == State::Off {
                continue;
            }
            let at = match files.iter().position(|(h, _)| h == harness) {
                Some(at) => at,
                None => {
                    let edited = match harness {
                        Harness::ClaudeCode => self.claude_code_file()?,
                        Harness::Codex => {
                            self.open_edited(self.codex_file(), Format::Toml, None)?
                        }
                        Harness::OpenCode => {
                            let (edited, rules) = self.opencode_file()?;
                            opencode_rules = rules;
                            edited
                        }
                    };
                    files.push((*harness, edited));
                    files.len() - 1
                }
            };
            let edited = &mut files[at].1;
            match harness {
                Harness::ClaudeCode => {
                    claude_code_switch_into(edited, &ClaudeKeys::of(item, entry), false)?
                }
                Harness::Codex => codex_switch_into(edited, item, false)?,
                Harness::OpenCode => {
                    opencode_rule_into(edited, &opencode_rules, item, entry, false)?
                }
            }
            steps.push(Step {
                harness: Some(*harness),
                change: Change::TurnOff {
                    item: item.name.clone(),
                },
                file: edited.file.clone(),
                sharing: None,
                project: None,
                kind: ItemKind::Skill,
            });
        }
        for (harness, edited) in &files {
            if *harness == Harness::ClaudeCode {
                continue; // Below, once the file is planned.
            }
            let listed = |item: &Item| turns.iter().any(|(id, h)| *id == item.id && h == harness);
            let skills: Vec<String> = self
                .reached(inventory, *harness, edited)?
                .into_iter()
                .filter(|item| !listed(item))
                .map(|item| item.name.clone())
                .collect();
            if !skills.is_empty() {
                return Err(TurnError::WouldAlsoTurnOff {
                    harness: *harness,
                    skills,
                });
            }
        }
        let claude_code = files.iter().any(|(h, _)| *h == Harness::ClaudeCode);
        let files: Vec<FileWrite> = files
            .into_iter()
            .map(|(_, edited)| FileWrite {
                format: edited.doc.format(),
                after: Some(edited.doc.text()),
                before: edited.before,
                edits: edited.edits,
                file: edited.file,
            })
            .collect();
        if claude_code {
            let own: Vec<&Path> = turns
                .iter()
                .filter(|(_, h)| *h == Harness::ClaudeCode)
                .filter_map(|(id, _)| inventory.all_skills().find(|item| item.id == *id))
                .map(|item| item.folder.path.as_path())
                .collect();
            let skills = self.claude_code_others(&files, None, &own);
            if !skills.is_empty() {
                return Err(TurnError::WouldAlsoTurnOff {
                    harness: Harness::ClaudeCode,
                    skills,
                });
            }
        }
        let plan = Plan {
            summary,
            steps,
            files,
            ..Plan::default()
        };
        // Like a single switch: a plan that edits nothing isn't a change.
        if plan.changes_nothing() {
            let (skill, harness) = turns.first().ok_or(TurnError::NotFound(String::new()))?;
            let item = find(inventory, skill, *harness)
                .map(|(item, _)| item.name.clone())
                .unwrap_or_else(|_| skill.clone());
            return Err(TurnError::NothingToChange {
                item,
                harness: *harness,
                on: false,
            });
        }
        Ok(plan)
    }

    /// Every Item in `inventory` (Everywhere) that `harness` would load
    /// differently with `edited`, worked out as the inventory reads states.
    /// Codex and OpenCode only: a Claude Code change is checked against every
    /// Skill it could reach by [`Iskillo::claude_code_others`].
    fn reached<'a>(
        &self,
        inventory: &'a Inventory,
        harness: Harness,
        edited: &Edited,
    ) -> Result<Vec<&'a Item>, TurnError> {
        let unreadable = unreadable(&edited.file);
        let codex = match harness {
            Harness::Codex => codex::SkillRules::parse(&edited.doc.text()).map_err(&unreadable)?,
            _ => codex::SkillRules::default(),
        };
        let opencode = match harness {
            Harness::OpenCode => {
                let (_, mut rules) = self.opencode_file()?;
                let settings = opencode::parse(&edited.doc.text()).map_err(&unreadable)?;
                rules.extend(opencode::rules_in(&settings));
                rules
            }
            _ => Vec::new(),
        };
        Ok(inventory
            .all_skills()
            .filter(|item| {
                let Some(entry) = item.entry(harness) else {
                    return false;
                };
                let state = match harness {
                    _ if entry.placement == Placement::ManagedElsewhere => entry.state,
                    Harness::ClaudeCode => entry.state,
                    Harness::Codex => codex.state(&item.name, &item.folder.path),
                    Harness::OpenCode => opencode::skill_state(&opencode, &opencode_id(entry)),
                };
                state != entry.state
            })
            .collect())
    }

    /// Whether `harness`'s Global switches can be read, and so whether the
    /// states the inventory gives can be trusted.
    pub(crate) fn switches_readable(&self, harness: Harness) -> Result<(), TurnError> {
        match harness {
            Harness::ClaudeCode => doc_value(&self.claude_code_file()?).map(drop),
            Harness::Codex => {
                let edited = self.open_edited(self.codex_file(), Format::Toml, None)?;
                codex::SkillRules::parse(&edited.doc.text())
                    .map(drop)
                    .map_err(unreadable(&edited.file))
            }
            Harness::OpenCode => {
                let (edited, _) = self.opencode_file()?;
                opencode::parse(&edited.doc.text())
                    .map(drop)
                    .map_err(unreadable(&edited.file))
            }
        }
    }
}

/// Whether a switch refuses, as it's planned, a Claude Code change that would
/// also switch other Skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Others<'a> {
    /// Refuse it: a switch on its own.
    Refuse,
    /// Refuse it unless the others are the Skills in these folders, which the
    /// change switches too (bulk: Skills asked for together).
    RefuseBut(&'a [PathBuf]),
    /// Leave it to the caller, which checks the whole change (bulk).
    Later,
}

/// What a Claude Code switch writes for one Skill in `skillOverrides`.
#[derive(Debug, Clone)]
pub(crate) struct ClaudeKeys {
    /// Its name, for a refusal.
    pub(crate) name: String,
    /// The keys Claude Code honours for it (see [`skill_keys`]).
    pub(crate) honoured: Vec<String>,
    /// Its SKILL.md name, where that differs: Claude Code ignores a key
    /// under it, but iskillo before #55 (and its installs) wrote one, so
    /// turning on or using the Everywhere setting removes it, but only while
    /// it holds `"on"` or `"off"`: any other value is someone's own (see
    /// [`leftovers_written`]), possibly another Skill's whose folder has
    /// that name.
    pub(crate) leftover: Vec<String>,
}

impl ClaudeKeys {
    pub(crate) fn of(item: &Item, entry: &HarnessEntry) -> ClaudeKeys {
        ClaudeKeys::new(skill_keys(entry), &item.name)
    }

    /// For a Skill being installed, which Claude Code will load from a folder
    /// entry named `folder`: nothing can be left over from it yet.
    pub(crate) fn folder(folder: &str) -> ClaudeKeys {
        ClaudeKeys {
            name: folder.to_owned(),
            honoured: vec![folder.to_owned()],
            leftover: Vec::new(),
        }
    }

    fn new(honoured: Vec<String>, name: &str) -> ClaudeKeys {
        let leftover = if honoured.iter().any(|key| key == name) {
            Vec::new()
        } else {
            vec![name.to_owned()]
        };
        ClaudeKeys {
            name: name.to_owned(),
            honoured,
            leftover,
        }
    }

    /// Every key, honoured first.
    pub(crate) fn all(&self) -> Vec<String> {
        self.honoured
            .iter()
            .chain(&self.leftover)
            .cloned()
            .collect()
    }
}

/// `skillOverrides` in Claude Code's settings, added to `edited`: `"off"`
/// under every key Claude Code honours, or every `"off"` removed.
fn claude_code_switch_into(
    edited: &mut Edited,
    keys: &ClaudeKeys,
    on: bool,
) -> Result<(), TurnError> {
    keep_listing(edited, keys)?;
    let unreadable = unreadable(&edited.file);
    let path = |name: &str| vec![SKILL_OVERRIDES.to_owned(), name.to_owned()];
    if on {
        for name in keys.all() {
            if edited.doc.get(&path(&name)) == Some(Value::from(OFF)) {
                let edits = edited.doc.set(&path(&name), None).map_err(&unreadable)?;
                edited.edits.extend(edits);
            }
        }
    } else {
        for name in &keys.honoured {
            let edits = edited
                .doc
                .set(&path(name), Some(Value::from(OFF)))
                .map_err(&unreadable)?;
            edited.edits.extend(edits);
        }
    }
    Ok(())
}

/// A permission rule for the Skill in `entry`, added to `edited`.
fn opencode_rule_into(
    edited: &mut Edited,
    others: &[opencode::Rule],
    item: &Item,
    entry: &HarnessEntry,
    on: bool,
) -> Result<(), TurnError> {
    let unreadable = unreadable(&edited.file);
    let id = opencode_switch_id(item, entry)?;
    let edits = opencode::turn_skill(&edited.doc, others, &id, on).map_err(&unreadable)?;
    edited.edits.extend(edits);
    Ok(())
}

/// `[[skills.config]]` rules for the Skill, added to `edited` (see
/// [`Iskillo::codex_switch`]).
pub(crate) fn codex_switch_into(
    edited: &mut Edited,
    item: &Item,
    on: bool,
) -> Result<(), TurnError> {
    let unreadable = unreadable(&edited.file);
    drop_codex_path_rules(edited, item, on)?;
    let toml = edited.doc.toml().expect("a TOML document");
    let still_off = codex::SkillRules::parse(&toml.text())
        .map_err(&unreadable)?
        .state(&item.name, &item.folder.path)
        == State::Off;
    if !on || still_off {
        let skill_md = codex::resolved(&item.folder.path.join("SKILL.md"));
        let mut entry = Map::new();
        entry.insert(
            "path".to_owned(),
            Value::from(skill_md.to_string_lossy().into_owned()),
        );
        entry.insert("enabled".to_owned(), Value::from(on));
        let config = vec!["skills".to_owned(), "config".to_owned()];
        let edit = toml.push_entry(&config, entry).map_err(&unreadable)?;
        edited.edits.push(edit);
    }
    Ok(())
}

/// The Skill `skill` (its inventory id or its name) and its entry for
/// `harness`, when that entry can be switched.
fn find<'a>(
    inventory: &'a Inventory,
    skill: &str,
    harness: Harness,
) -> Result<(&'a Item, &'a HarnessEntry), TurnError> {
    let by_name = |item: &&Item| item.name == skill;
    let item = inventory
        .all_skills()
        .find(|item| item.id == skill)
        // By name, preferring a Skill `harness` sees.
        .or_else(|| {
            inventory
                .all_skills()
                .filter(by_name)
                .find(|item| item.entry(harness).is_some())
        })
        .or_else(|| inventory.all_skills().find(by_name))
        .ok_or_else(|| TurnError::NotFound(skill.to_owned()))?;
    let entry = item.entry(harness).ok_or_else(|| TurnError::NotSeenBy {
        item: item.name.clone(),
        harness,
    })?;
    if entry.placement == Placement::ManagedElsewhere {
        return Err(TurnError::ManagedElsewhere {
            item: item.name.clone(),
        });
    }
    if entry.no_switch == Some(NotPossible::Organization) {
        return Err(TurnError::SetByOrganization {
            item: item.name.clone(),
            harness,
        });
    }
    Ok((item, entry))
}

fn plan(
    summary: String,
    harness: Harness,
    change: Change,
    project: Option<ShownPath>,
    mut edited: Vec<Edited>,
) -> Plan {
    // A file the change leaves as it is isn't written.
    edited.retain(|edited| !edited.edits.is_empty());
    let steps = edited
        .iter()
        .filter(|edited| !edited.quiet)
        .map(|edited| Step {
            harness: Some(harness),
            change: change.clone(),
            file: edited.file.clone(),
            sharing: edited.sharing,
            project: project.clone(),
            kind: ItemKind::Skill,
        })
        .collect();
    let files = edited
        .into_iter()
        .map(|edited| FileWrite {
            format: edited.doc.format(),
            after: Some(edited.doc.text()),
            before: edited.before,
            edits: edited.edits,
            file: edited.file,
        })
        .collect();
    Plan {
        summary,
        steps,
        files,
        ..Plan::default()
    }
}

/// Makes `edited`'s `skillOverrides` give `wanted`: when the files under it
/// already give that (`below`), by removing its own keys for the Skill;
/// otherwise by writing `"on"` or `"off"` under every key Claude Code honours
/// (and removing a leftover one).
fn set_override(
    edited: &mut Edited,
    keys: &ClaudeKeys,
    wanted: State,
    below: State,
) -> Result<(), TurnError> {
    keep_listing(edited, keys)?;
    let mut ours = keys.honoured.clone();
    ours.extend(leftovers_written(edited, keys));
    if wanted == below {
        return remove_overrides(edited, &ours);
    }
    let unreadable = unreadable(&edited.file);
    let value = if wanted == State::On { ON } else { OFF };
    for key in &keys.honoured {
        let path = vec![SKILL_OVERRIDES.to_owned(), key.clone()];
        let edits = edited
            .doc
            .set(&path, Some(Value::from(value)))
            .map_err(&unreadable)?;
        edited.edits.extend(edits);
    }
    let leftovers = leftovers_written(edited, keys);
    remove_overrides(edited, &leftovers)
}

/// The leftover keys (see [`ClaudeKeys::leftover`]) in `edited` holding a
/// value iskillo writes, `"on"` or `"off"`: any other is the user's own.
fn leftovers_written(edited: &Edited, keys: &ClaudeKeys) -> Vec<String> {
    keys.leftover
        .iter()
        .filter(|key| {
            let value = edited
                .doc
                .get(&[SKILL_OVERRIDES.to_owned(), (*key).clone()]);
            matches!(value.as_ref().and_then(Value::as_str), Some(ON | OFF))
        })
        .cloned()
        .collect()
}

/// Refuses a switch that would overwrite or remove a value iskillo never
/// writes (a [`Listing`]) under a key Claude Code honours in `edited`.
fn keep_listing(edited: &Edited, keys: &ClaudeKeys) -> Result<(), TurnError> {
    for key in &keys.honoured {
        let value = edited.doc.get(&[SKILL_OVERRIDES.to_owned(), key.clone()]);
        if let Some(listing) = listing_of(value.as_ref().and_then(Value::as_str)) {
            return Err(TurnError::SetInClaudeCode {
                item: keys.name.clone(),
                listing,
                file: edited.file.shown.clone(),
            });
        }
    }
    Ok(())
}

/// Removes every key `edited`'s `skillOverrides` has for the Skill.
pub(crate) fn remove_overrides(edited: &mut Edited, keys: &[String]) -> Result<(), TurnError> {
    let unreadable = unreadable(&edited.file);
    for key in keys {
        let path = vec![SKILL_OVERRIDES.to_owned(), key.clone()];
        if edited.doc.get(&path).is_some() {
            let edits = edited.doc.set(&path, None).map_err(&unreadable)?;
            edited.edits.extend(edits);
        }
    }
    Ok(())
}

/// Removes this Skill's own path rules from Codex's `config.toml`, last first
/// so indexes stay valid: every one, or with `only_off` only those that turn
/// it off.
pub(crate) fn drop_codex_path_rules(
    edited: &mut Edited,
    item: &Item,
    only_off: bool,
) -> Result<(), TurnError> {
    let unreadable = unreadable(&edited.file);
    let toml = edited.doc.toml().expect("a TOML document");
    let config = vec!["skills".to_owned(), "config".to_owned()];
    let skill_md = codex::resolved(&item.folder.path.join("SKILL.md"));
    let own: Vec<usize> = toml
        .entries(&config)
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.get("name").is_none()
                && entry
                    .get("path")
                    .and_then(Value::as_str)
                    .is_some_and(|path| codex::resolved(Path::new(path)) == skill_md)
                && (!only_off || entry.get("enabled") == Some(&Value::from(false)))
        })
        .map(|(index, _)| index)
        .collect();
    for index in own.into_iter().rev() {
        let edit = toml.remove_entry(&config, index).map_err(&unreadable)?;
        edited.edits.push(edit);
    }
    Ok(())
}

/// The Skill's id in OpenCode: the folder name it loads it from.
pub(crate) fn opencode_id(entry: &HarnessEntry) -> String {
    entry
        .seen_at
        .first()
        .and_then(|seen| seen.path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Like [`opencode_id`], for a rule about only this Skill. OpenCode reads `*`
/// and `?` in a rule as wildcards and has no way to write them plainly, so a
/// rule for a folder named that way would reach other Skills too.
fn opencode_switch_id(item: &Item, entry: &HarnessEntry) -> Result<String, TurnError> {
    let id = opencode_id(entry);
    if id.contains(['*', '?']) {
        return Err(TurnError::NameIsAPattern {
            item: item.name.clone(),
            harness: Harness::OpenCode,
        });
    }
    Ok(id)
}

/// The parsed contents of a JSON settings file being edited.
fn doc_value(edited: &Edited) -> Result<Value, TurnError> {
    let text = edited.doc.text();
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    crate::parse::json(&text).map_err(|e| unreadable(&edited.file)(e.to_string()))
}

impl Iskillo {
    /// Refuses a plan that would leave every file as it was: it would report
    /// a change that wasn't made. In a bulk change's view such a plan is
    /// returned, and the bulk change skips the Item with the same refusal
    /// unless an earlier Item's setting switches it (see
    /// [`Iskillo::planning_a_bulk_change`]).
    fn changes_something(
        &self,
        plan: &Plan,
        item: &Item,
        harness: Harness,
        on: bool,
    ) -> Result<(), TurnError> {
        if plan.changes_nothing() && !self.planning_a_bulk_change() {
            return Err(TurnError::NothingToChange {
                item: item.name.clone(),
                harness,
                on,
            });
        }
        Ok(())
    }
}

/// Refuses a Project plan, made without the user choosing how to save it,
/// that writes a file the team shares through git (ADR 0006): the user
/// chooses Shared via git first.
fn shared_chosen(plan: &Plan, harness: Harness) -> Result<(), TurnError> {
    match plan.first_shared_file() {
        Some(file) => Err(TurnError::SharedNotChosen {
            harness,
            file: file.shown.clone(),
        }),
        None => Ok(()),
    }
}

fn project_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string())
}

pub(crate) fn unreadable(file: &ShownPath) -> impl Fn(String) -> TurnError + use<> {
    let shown = file.shown.clone();
    move |reason| {
        if reason == crate::parse::ENV_VALUE {
            TurnError::ValueFromEnv {
                file: shown.clone(),
            }
        } else {
            TurnError::SettingsUnreadable {
                file: shown.clone(),
                reason,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_name_opencode_reads_as_a_pattern_has_no_switch_of_its_own() {
        for (folder, pattern) in [("*", true), ("to?l", true), ("tool", false)] {
            let seen = ShownPath {
                path: Path::new("skills").join(folder),
                shown: folder.to_owned(),
            };
            let item = Item {
                id: format!("folder/{folder}"),
                kind: ItemKind::Skill,
                name: "tool".to_owned(),
                description: None,
                category: None,
                folder: seen.clone(),
                harnesses: Vec::new(),
                unseen: Vec::new(),
            };
            let entry = HarnessEntry {
                harness: Harness::OpenCode,
                state: State::On,
                placement: Placement::Native,
                seen_at: vec![seen],
                project: None,
                listing: None,
                no_switch: None,
                library_gone: false,
            };

            let id = opencode_switch_id(&item, &entry);

            assert_eq!(id.is_err(), pattern, "{folder}: {id:?}");
        }
    }
}
