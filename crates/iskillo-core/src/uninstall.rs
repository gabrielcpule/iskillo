//! Uninstall a Library Skill (#33), after a preview of everything it changes.
//!
//! What an uninstall does, in one plan and one Activity entry:
//!
//! - moves the Skill's folder out of the Library (`~/.agents/skills/<name>`)
//!   into iskillo's data folder, whole, where it's kept for the Undo
//!   ([`FolderWrite::MoveAside`]; see [`crate::folders`]). It's never
//!   deleted here: its Undo moves it back exactly as it was;
//! - removes its record from the `npx skills` lock through [`LockWrite`], so
//!   every other byte of the lock stays (ADR 0001);
//! - removes every link (a junction on Windows) to that folder in each AI
//!   tool's own Skills folder (`~/.claude/skills`, `~/.codex/skills`,
//!   `~/.config/opencode/skills`), with [`FolderWrite::RemoveLink`], keeping
//!   each link's target as written so the Undo makes it again exactly, and
//!   every link to it inside the Library itself (another name for it there),
//!   which is the Library's own: its step has no AI tool;
//! - removes the settings that are only about it, which would otherwise be
//!   about nothing: Claude Code's `"on"`/`"off"` under its keys in
//!   `skillOverrides`, Everywhere and in each Project's Just-me files; Codex's
//!   `[[skills.config]]` path rules for its `SKILL.md`; OpenCode's permission
//!   rules for exactly its id, in its global settings files.
//!
//! What it leaves, and names in the preview ([`UninstallPlan::kept`] and
//! [`UninstallPlan::broken_links`]):
//!
//! - a Project's Shared-via-git settings (Claude Code's `.claude/settings.json`,
//!   OpenCode's project files): teammates may still use the Skill, and the
//!   setting reaches them through git;
//! - a setting another Skill shares (Claude Code and OpenCode key Skills by
//!   folder name, so a Project's own Skill can have the same key): removing
//!   it would turn that one on or off. Each file is checked by working out
//!   every Skill's state again with it written, as Install does
//!   ([`Iskillo::states_changed`]);
//! - a link to the folder in a Project's own files: it's the Project's (maybe
//!   committed), so iskillo leaves it, and the preview says it will lead
//!   nowhere;
//! - a frozen copy pinned from it for an AI tool ([`crate::pins`],
//!   [`UninstallPlan::pinned`]): it's the user's choice to keep that version,
//!   a folder of its own that keeps working without the Library, so it stays
//!   (and stays pinned). Claude Code's settings under its folder name are
//!   the copy's too, so they're kept as about another Skill.
//!
//! Only Skills in the Library are uninstalled here. One that Orchestra
//! installed is uninstalled with Orchestra, one that comes with a Plugin with
//! its Plugin, and a plain folder in an AI tool's own Skills folder or a
//! Project's own Skill isn't in the Library: each is refused, saying so.
//!
//! What a later change needs to know about what an uninstall removed is all
//! in its Activity entry: the steps (each AI tool, change and file), the
//! files with their backups, and the folders, where the Library folder's
//! [`FolderWrite::MoveAside`] names the place in the data folder it's kept
//! (`kept`) and each [`FolderWrite::RemoveLink`] the link and its target.

use crate::detail::Installer;
use crate::detect::{description, join};
use crate::folders;
use crate::inventory::claude_code::skill_keys;
use crate::inventory::project as inventory_project;
use crate::inventory::{Item, Scope, Source};
use crate::library::{self, LockWrite};
use crate::opencode;
use crate::plan::{Change, FileWrite, FolderWrite, Plan, Sharing, Step};
use crate::read::Fence;
use crate::turn::{Edited, drop_codex_path_rules, opencode_id};
use crate::writes::{WriteError, read_optional};
use crate::{ActivityEntry, Format, Harness, Iskillo, ShownPath, TurnError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// An uninstall worked out but not yet made: what the preview shows.
/// Serialized without any file's contents, and never deserialized (see
/// [`crate::plan`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallPlan {
    /// The Skill's id in the inventory.
    pub item_id: String,
    /// Its name.
    pub skill: String,
    /// Its folder in the Library.
    pub folder: ShownPath,
    /// Each AI tool that uses it now, in [`Harness`] order.
    pub harnesses: Vec<UninstallHarness>,
    /// Links to it that iskillo leaves, because they're in a Project's own
    /// files: they'll lead nowhere, so that Project stops having it.
    pub broken_links: Vec<BrokenLink>,
    /// Settings about it that stay, and why.
    pub kept: Vec<KeptSetting>,
    /// Frozen copies pinned from it (see [`crate::pins`]), which stay where
    /// they are: they're the user's choice to keep that version, and they
    /// keep working.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<PinnedCopy>,
    /// The steps and the exact writes. Its first step is the Library folder.
    pub plan: Plan,
}

/// One AI tool that loses the Skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallHarness {
    pub harness: Harness,
    /// It reads the Library itself, so it stops seeing the Skill once the
    /// folder is gone.
    pub reads_library: bool,
    /// The links it reaches the Skill through, which go.
    pub links: Vec<ShownPath>,
}

/// A pinned copy of the Skill that the uninstall leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedCopy {
    pub harness: Harness,
    pub copy: ShownPath,
}

/// A link to the Skill's folder that iskillo leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrokenLink {
    pub link: ShownPath,
    /// The Project it's in, by name.
    pub project: Option<String>,
}

/// A setting about the Skill that the uninstall leaves as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptSetting {
    pub harness: Harness,
    pub file: ShownPath,
    /// The Project it's in, by name; `None` for the AI tool's own settings.
    pub project: Option<String>,
    pub reason: KeptReason,
}

/// Why a setting stays. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeptReason {
    /// It's in a file shared with the team through git.
    SharedViaGit,
    /// The same key is about other Skills too (`skills`, by name), which
    /// removing it would turn on or off.
    #[serde(rename_all = "camelCase")]
    OtherSkillsUseIt { skills: Vec<String> },
    /// The file is in the Project but leads outside it through a link, so
    /// iskillo doesn't write there.
    OutsideProject,
    /// A Pin of it in this AI tool depends on it: Codex's switch that keeps
    /// the Library entry off while the pinned copy is on (see
    /// [`crate::pins`]). Removed, the Skill coming back into the Library
    /// would be loaded twice there.
    PinnedThere,
}

/// Why an uninstall couldn't be planned or made. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UninstallError {
    #[error("there's no skill {0}")]
    NotFound(String),
    #[error("{item} was installed by {}. Uninstall it with {}.", .installer.name(), .installer.name())]
    InstalledBy { item: String, installer: Installer },
    #[error("{item} comes with the {plugin} plugin. Uninstall the plugin instead.")]
    ComesWithPlugin { item: String, plugin: String },
    #[error(
        "{item} isn't in your library ({}), so iskillo doesn't uninstall it. To stop using it, turn it off.",
        .folder.shown
    )]
    NotInLibrary { item: String, folder: ShownPath },
    #[error(
        "{item}'s place in your library ({}) is a link, not its folder, so iskillo doesn't uninstall it",
        .folder.shown
    )]
    NotAFolder { item: String, folder: ShownPath },
    #[error(
        "{item}'s folder also holds other skills ({}), which uninstalling it would remove too, so iskillo doesn't uninstall it",
        .nested.join(", ")
    )]
    NestedSkills { item: String, nested: Vec<String> },
    #[error(
        "more than one skill in your library is called {item}, so name the one to uninstall by its id: {}",
        .ids.join(", ")
    )]
    Ambiguous { item: String, ids: Vec<String> },
    #[error("couldn't read {file}: {reason}")]
    Unreadable { file: String, reason: String },
    #[error(
        "{file} changed after this was shown, so nothing was uninstalled. Look again and retry."
    )]
    ChangedSincePlanned { file: String },
    #[error(transparent)]
    Write(#[from] WriteError),
}

impl UninstallError {
    /// A settings file `file` that couldn't be read or edited, naming it.
    fn in_file(file: &str) -> impl Fn(TurnError) -> UninstallError + '_ {
        move |error| match error {
            TurnError::SettingsUnreadable { file, reason } => {
                UninstallError::Unreadable { file, reason }
            }
            other => UninstallError::Unreadable {
                file: file.to_owned(),
                reason: other.to_string(),
            },
        }
    }
}

impl Installer {
    /// The installer's name, as people know it.
    pub fn name(self) -> &'static str {
        match self {
            Installer::Orchestra => "Orchestra",
        }
    }
}

impl Iskillo {
    /// Plans uninstalling the Library Skill `item` (its inventory id, or its
    /// name): what goes, what stays and why (see the module docs). Reads
    /// only; nothing is written until [`Iskillo::uninstall`].
    pub fn plan_uninstall(&self, item: &str) -> Result<UninstallPlan, UninstallError> {
        let planned = self.plan_uninstall_now(item)?;
        if let Some((file, reason)) = crate::writes::outside_project(self.home(), &planned.plan) {
            return Err(UninstallError::Unreadable { file, reason });
        }
        Ok(planned)
    }

    /// Uninstalls exactly what `shown` (from [`Iskillo::plan_uninstall`])
    /// said: plans it again and refuses, changing nothing, if that makes a
    /// different change (a file or the folder changed meanwhile). Returns the
    /// one Activity entry, whose Undo puts everything back.
    pub fn uninstall(&self, shown: &UninstallPlan) -> Result<ActivityEntry, UninstallError> {
        let writing = self.start_writing()?;
        let changed = |file: String| UninstallError::ChangedSincePlanned { file };
        let fresh = self
            .plan_uninstall_now(&shown.item_id)
            .map_err(|e| match e {
                UninstallError::NotFound(_) => changed(shown.folder.shown.clone()),
                other => other,
            })?;
        if !fresh.plan.same_change_as(&shown.plan) {
            let file = shown
                .plan
                .files
                .iter()
                .find(|write| read_optional(&write.file.path).ok().as_ref() != Some(&write.before))
                .map(|write| write.file.shown.clone())
                .unwrap_or_else(|| shown.folder.shown.clone());
            return Err(changed(file));
        }
        Ok(self.apply_holding(&writing, &fresh.plan)?)
    }

    fn plan_uninstall_now(&self, asked: &str) -> Result<UninstallPlan, UninstallError> {
        let inventory = self.inventory(Scope::Global);
        let in_library =
            |source: &Source| matches!(source, Source::NpxSkills { .. } | Source::Library);
        // An id names one Skill. A name may be several: a Library Skill wins
        // (another is refused as what it is), and two in the Library are
        // refused rather than guessed between.
        let mut by_id: Option<(&Source, &Item)> = None;
        let mut named: Vec<(&Source, &Item)> = Vec::new();
        for group in &inventory.skills {
            for item in &group.items {
                if item.id == asked && by_id.is_none() {
                    by_id = Some((&group.source, item));
                } else if item.name == asked {
                    named.push((&group.source, item));
                }
            }
        }
        let library: Vec<(&Source, &Item)> = named
            .iter()
            .copied()
            .filter(|(source, _)| in_library(source))
            .collect();
        if by_id.is_none() && library.len() > 1 {
            return Err(UninstallError::Ambiguous {
                item: asked.to_owned(),
                ids: library.iter().map(|(_, item)| item.id.clone()).collect(),
            });
        }
        let found = by_id
            .or_else(|| library.first().copied())
            .or_else(|| named.first().copied());
        let (source, item) = found.ok_or_else(|| UninstallError::NotFound(asked.to_owned()))?;
        let not_in_library = || UninstallError::NotInLibrary {
            item: item.name.clone(),
            folder: item.folder.clone(),
        };
        match source {
            Source::Orchestra => {
                return Err(UninstallError::InstalledBy {
                    item: item.name.clone(),
                    installer: Installer::Orchestra,
                });
            }
            Source::Plugin { plugin, .. } => {
                return Err(UninstallError::ComesWithPlugin {
                    item: item.name.clone(),
                    plugin: plugin.clone(),
                });
            }
            Source::Folder | Source::Project => return Err(not_in_library()),
            Source::NpxSkills { .. } | Source::Library => {}
        }

        let home = self.homes();
        let library_folder = join(&home, library::FOLDER);
        let library_real = dunce::canonicalize(&library_folder).map_err(|_| not_in_library())?;
        let rel = item
            .folder
            .path
            .strip_prefix(&library_real)
            .map_err(|_| not_in_library())?;
        let mut parts = rel.components();
        let (Some(name), None) = (parts.next(), parts.next()) else {
            return Err(not_in_library());
        };
        let name = name.as_os_str().to_string_lossy().into_owned();
        let folder = self.shown(crate::detect::in_folder(&library_folder, &name));
        if folders::is_link(&folder.path) {
            return Err(UninstallError::NotAFolder {
                item: item.name.clone(),
                folder,
            });
        }
        let unreadable_folder = |e: std::io::Error| UninstallError::Unreadable {
            file: folder.shown.clone(),
            reason: e.to_string(),
        };
        let hash = folders::tree_hash(&folder.path).map_err(unreadable_folder)?;
        let nested = folders::nested_skills(&folder.path).map_err(unreadable_folder)?;
        if !nested.is_empty() {
            return Err(UninstallError::NestedSkills {
                item: item.name.clone(),
                nested,
            });
        }

        let mut planned = Planned::new();
        planned.step(
            None,
            Change::Uninstall {
                item: item.name.clone(),
            },
            folder.clone(),
            None,
        );
        if matches!(source, Source::NpxSkills { .. }) {
            let lock_file = self.shown(library::lock_path(
                &home,
                self.environment.xdg_state_home.as_deref(),
            ));
            let unreadable = |reason: String| UninstallError::Unreadable {
                file: lock_file.shown.clone(),
                reason,
            };
            let mut lock = LockWrite::read(lock_file.clone()).map_err(unreadable)?;
            lock.set_skill(&name, None).map_err(unreadable)?;
            let write = lock.into_file_write();
            if !write.edits.is_empty() {
                planned.step(
                    None,
                    Change::Uninstall {
                        item: item.name.clone(),
                    },
                    lock_file,
                    None,
                );
                planned.plan.files.push(write);
            }
        }

        // Links in each AI tool's own Skills folders go first, then the folder.
        // A link to it inside the Library itself (another name for it) is the
        // Library's own (no AI tool's): it goes too, or it would lead nowhere.
        let mut links: Vec<(Option<Harness>, ShownPath)> = links_to(&library_folder, &folder.path)
            .into_iter()
            .map(|link| (None, self.shown(link)))
            .collect();
        let mut looked: Vec<PathBuf> = Vec::new();
        for harness in HARNESSES {
            for rel in description(harness).skill_folders {
                let skills = home.join(rel);
                if folders::same_place(&skills, &library_folder)
                    || looked.iter().any(|seen| folders::same_place(seen, &skills))
                {
                    continue;
                }
                looked.push(skills.clone());
                for link in links_to(&skills, &folder.path) {
                    links.push((Some(harness), self.shown(link)));
                }
            }
        }
        for (harness, link) in &links {
            let target = link_target(&link.path, &folder.path);
            planned.folders.push(FolderWrite::RemoveLink {
                at: link.clone(),
                target,
            });
            planned.step(
                *harness,
                Change::Unlink {
                    item: item.name.clone(),
                },
                link.clone(),
                None,
            );
        }
        planned.folders.push(FolderWrite::MoveAside {
            at: folder.clone(),
            hash,
            kept: None,
        });

        // Links in Projects' own files stay, and stop working.
        let projects = self.project_folders();
        let mut broken_links = Vec::new();
        for (project_name, project) in &projects {
            let mut seen: Vec<PathBuf> = Vec::new();
            for harness in HARNESSES {
                for rel in inventory_project::skill_folders(harness) {
                    let skills = join(project, rel);
                    if seen.contains(&skills) {
                        continue;
                    }
                    seen.push(skills.clone());
                    for link in links_to(&skills, &folder.path) {
                        broken_links.push(BrokenLink {
                            link: self.shown(link),
                            project: Some(project_name.clone()),
                        });
                    }
                }
            }
        }

        // The settings about it.
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut kept: Vec<KeptSetting> = Vec::new();
        let claude_keys = self.claude_keys(item, &name);
        let claude_user = self.shown(join(&home, description(Harness::ClaudeCode).skill_switches));
        let mut edited = self.open_for_uninstall(claude_user, Format::Json, None)?;
        clear_claude(&mut edited, &claude_keys)
            .map_err(UninstallError::in_file(&edited.file.shown))?;
        candidates.push(Candidate::new(Harness::ClaudeCode, None, edited));
        for (project_name, project) in &projects {
            let fence = Fence::of(&home, project);
            let project_shown = self.shown(project.clone());
            let mut just_me = vec![self.claude_local_file(project)];
            just_me.extend(self.claude_beside_file(project));
            for file in just_me {
                let already = candidates
                    .iter()
                    .any(|c| folders::same_place(&c.edited.file.path, &file.path));
                if already {
                    continue;
                }
                if fence.check(&file.path).is_err() {
                    kept.push(KeptSetting {
                        harness: Harness::ClaudeCode,
                        file,
                        project: Some(project_name.clone()),
                        reason: KeptReason::OutsideProject,
                    });
                    continue;
                }
                let mut edited =
                    self.open_for_uninstall(file, Format::Json, Some(Sharing::JustMe))?;
                clear_claude(&mut edited, &claude_keys)
                    .map_err(UninstallError::in_file(&edited.file.shown))?;
                let mut candidate = Candidate::new(Harness::ClaudeCode, None, edited);
                candidate.project = Some((project_name.clone(), project_shown.clone()));
                candidates.push(candidate);
            }
            // Shared via git: left, and named.
            let shared = self.claude_shared_file(project);
            if fence.check(&shared.path).is_ok() {
                let mut edited =
                    self.open_for_uninstall(shared, Format::Json, Some(Sharing::SharedViaGit))?;
                clear_claude(&mut edited, &claude_keys)
                    .map_err(UninstallError::in_file(&edited.file.shown))?;
                if !edited.edits.is_empty() {
                    kept.push(KeptSetting {
                        harness: Harness::ClaudeCode,
                        file: edited.file,
                        project: Some(project_name.clone()),
                        reason: KeptReason::SharedViaGit,
                    });
                }
            }
            for path in opencode::project_settings_files(project) {
                if fence.check(&path).is_err() {
                    continue;
                }
                let mut edited = self.open_for_uninstall(
                    self.shown(path),
                    Format::Jsonc,
                    Some(Sharing::SharedViaGit),
                )?;
                clear_opencode(&mut edited, &self.opencode_ids(item, &name))
                    .map_err(UninstallError::in_file(&edited.file.shown))?;
                if !edited.edits.is_empty() {
                    kept.push(KeptSetting {
                        harness: Harness::OpenCode,
                        file: edited.file,
                        project: Some(project_name.clone()),
                        reason: KeptReason::SharedViaGit,
                    });
                }
            }
        }
        let mut edited = self.open_for_uninstall(self.codex_file(), Format::Toml, None)?;
        drop_codex_path_rules(&mut edited, item, false)
            .map_err(UninstallError::in_file(&edited.file.shown))?;
        let pinned_in_codex = self
            .pinned_harnesses(&item.folder.path)
            .iter()
            .any(|(harness, _)| *harness == Harness::Codex);
        if pinned_in_codex && !edited.edits.is_empty() {
            // Its path rules are the Pin's own switch: they keep the Library
            // entry off if the Skill comes back (`npx skills add`, Install).
            kept.push(KeptSetting {
                harness: Harness::Codex,
                file: edited.file,
                project: None,
                reason: KeptReason::PinnedThere,
            });
        } else {
            candidates.push(Candidate::new(Harness::Codex, None, edited));
        }
        for path in opencode::settings_files(&home) {
            let mut edited = self.open_for_uninstall(self.shown(path), Format::Jsonc, None)?;
            clear_opencode(&mut edited, &self.opencode_ids(item, &name))
                .map_err(UninstallError::in_file(&edited.file.shown))?;
            candidates.push(Candidate::new(Harness::OpenCode, None, edited));
        }

        // Each file only while it changes no other Skill, with the ones
        // before it written too.
        let except: Vec<(Harness, &Path)> = HARNESSES
            .iter()
            .map(|&harness| (harness, item.folder.path.as_path()))
            .collect();
        let mut accepted: Vec<FileWrite> = Vec::new();
        for candidate in candidates {
            if candidate.edited.edits.is_empty() {
                continue;
            }
            let write = file_write(&candidate.edited);
            let mut trial = accepted.clone();
            trial.push(write.clone());
            let changed = self.states_changed(&trial, None, &except);
            if !changed.is_empty() {
                let mut skills: Vec<String> = changed.into_iter().map(|c| c.name).collect();
                skills.sort();
                skills.dedup();
                kept.push(KeptSetting {
                    harness: candidate.harness,
                    file: candidate.edited.file.clone(),
                    project: candidate.project.as_ref().map(|(name, _)| name.clone()),
                    reason: KeptReason::OtherSkillsUseIt { skills },
                });
                continue;
            }
            accepted.push(write.clone());
            planned.step(
                Some(candidate.harness),
                Change::ClearSetting {
                    item: item.name.clone(),
                },
                candidate.edited.file.clone(),
                candidate.edited.sharing,
            );
            if let Some(step) = planned.plan.steps.last_mut() {
                step.project = candidate.project.as_ref().map(|(_, folder)| folder.clone());
            }
            planned.plan.files.push(write);
        }

        // A link it removes that Make available made leaves no record behind.
        let removed: Vec<&Path> = links.iter().map(|(_, link)| link.path.as_path()).collect();
        if let Some(record) = self.record_without(&removed) {
            planned.plan.files.push(record);
        }

        let mut harnesses = Vec::new();
        for &harness in &inventory.harnesses {
            let entry = item.entry(harness);
            let reads_library = entry.is_some_and(|entry| {
                entry.seen_at.iter().any(|seen| {
                    seen.path.starts_with(&library_folder) && !folders::is_link(&seen.path)
                })
            });
            let reached: Vec<ShownPath> = entry
                .map(|entry| {
                    entry
                        .seen_at
                        .iter()
                        .filter(|seen| links.iter().any(|(_, link)| link.path == seen.path))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let has_steps = planned
                .plan
                .steps
                .iter()
                .any(|s| s.harness == Some(harness));
            if entry.is_some() || has_steps {
                harnesses.push(UninstallHarness {
                    harness,
                    reads_library,
                    links: reached,
                });
            }
        }

        let mut plan = planned.finish();
        plan.summary = format!(
            "Uninstall {} from your library and every AI tool.",
            item.name
        );
        Ok(UninstallPlan {
            item_id: item.id.clone(),
            skill: item.name.clone(),
            folder,
            harnesses,
            broken_links,
            kept,
            pinned: self
                .pinned_harnesses(&item.folder.path)
                .into_iter()
                .map(|(harness, copy)| PinnedCopy { harness, copy })
                .collect(),
            plan,
        })
    }

    /// Every Project and worktree iskillo knows, by name and real folder.
    fn project_folders(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        for project in self.projects().projects {
            out.push((project.name.clone(), project.folder.path.clone()));
            for worktree in project.worktrees {
                out.push((worktree.name, worktree.folder.path));
            }
        }
        out
    }

    /// The `skillOverrides` keys Claude Code may have for the Skill: the
    /// folder entry it loads it from, the Library folder's name, and its
    /// `SKILL.md` name (which iskillo wrote before #55).
    fn claude_keys(&self, item: &Item, folder_name: &str) -> Vec<String> {
        let mut keys: Vec<String> = item
            .entry(Harness::ClaudeCode)
            .map(skill_keys)
            .unwrap_or_default();
        for key in [folder_name, item.name.as_str()] {
            if !keys.iter().any(|k| k == key) {
                keys.push(key.to_owned());
            }
        }
        keys
    }

    /// The ids OpenCode may have rules for the Skill under: the folder entry
    /// it loads it from, and the Library folder's name. A name with `*` or
    /// `?` would be a pattern reaching other Skills, so it's left out.
    fn opencode_ids(&self, item: &Item, folder_name: &str) -> Vec<String> {
        let mut ids: Vec<String> = item
            .entry(Harness::OpenCode)
            .map(opencode_id)
            .into_iter()
            .collect();
        if !ids.iter().any(|id| id == folder_name) {
            ids.push(folder_name.to_owned());
        }
        ids.retain(|id| !id.is_empty() && !id.contains(['*', '?']));
        ids
    }
}

const HARNESSES: [Harness; 3] = [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode];

/// A settings file the uninstall may clear, before it's checked.
struct Candidate {
    harness: Harness,
    /// The Project it's in: its name and folder.
    project: Option<(String, ShownPath)>,
    edited: Edited,
}

impl Candidate {
    fn new(harness: Harness, project: Option<(String, ShownPath)>, edited: Edited) -> Candidate {
        Candidate {
            harness,
            project,
            edited,
        }
    }
}

/// The plan being put together.
struct Planned {
    plan: Plan,
    folders: Vec<FolderWrite>,
}

impl Planned {
    fn new() -> Planned {
        Planned {
            plan: Plan::default(),
            folders: Vec::new(),
        }
    }

    fn step(
        &mut self,
        harness: Option<Harness>,
        change: Change,
        file: ShownPath,
        sharing: Option<Sharing>,
    ) {
        self.plan.steps.push(Step {
            harness,
            change,
            file,
            sharing,
            project: None,
            kind: crate::inventory::ItemKind::Skill,
        });
    }

    fn finish(mut self) -> Plan {
        self.plan.folders = self.folders;
        self.plan
    }
}

fn file_write(edited: &Edited) -> FileWrite {
    FileWrite {
        file: edited.file.clone(),
        format: edited.doc.format(),
        before: edited.before.clone(),
        after: Some(edited.doc.text()),
        edits: edited.edits.clone(),
    }
}

impl Iskillo {
    /// [`Iskillo::open_edited`], naming `file` if it can't be read.
    fn open_for_uninstall(
        &self,
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
    ) -> Result<Edited, UninstallError> {
        let shown = file.shown.clone();
        self.open_edited(file, format, sharing)
            .map_err(UninstallError::in_file(&shown))
    }
}

/// The links (or junctions) in `skills` that lead to `folder`, by name.
fn links_to(skills: &Path, folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(skills) else {
        return Vec::new();
    };
    let mut links: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| folders::is_link_to(path, folder))
        .collect();
    links.sort();
    links
}

/// The target to make the link at `link` again with: as it's written on
/// Unix (relative or not); a junction's is the folder's absolute path.
fn link_target(link: &Path, folder: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        std::fs::read_link(link).unwrap_or_else(|_| folder.to_path_buf())
    }
    #[cfg(not(unix))]
    {
        let _ = link;
        folder.to_path_buf()
    }
}

/// Removes `"on"` and `"off"` under each of `keys` in `skillOverrides`.
/// Any other value is a way of listing it that the user chose in Claude Code,
/// and stays.
fn clear_claude(edited: &mut Edited, keys: &[String]) -> Result<(), TurnError> {
    let unreadable = crate::turn::unreadable(&edited.file);
    for key in keys {
        let path = vec!["skillOverrides".to_owned(), key.clone()];
        let value = edited.doc.get(&path);
        if matches!(value.as_ref().and_then(Value::as_str), Some("on" | "off")) {
            let edits = edited.doc.set(&path, None).map_err(&unreadable)?;
            edited.edits.extend(edits);
        }
    }
    Ok(())
}

/// Removes OpenCode's rules for exactly each of `ids` (wider rules stay:
/// they may cover other Skills).
fn clear_opencode(edited: &mut Edited, ids: &[String]) -> Result<(), TurnError> {
    let unreadable = crate::turn::unreadable(&edited.file);
    for id in ids {
        let edits = opencode::drop_skill_rules(&edited.doc, id).map_err(&unreadable)?;
        edited.edits.extend(edits);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_refusal_names_its_file() {
        let file = "~/.config/opencode/opencode.jsonc";
        let error = UninstallError::in_file(file)(TurnError::ValueFromEnv {
            file: file.to_owned(),
        });

        let said = error.to_string();
        assert!(
            said.starts_with(&format!("couldn't read {file}: ")),
            "{said}"
        );
    }
}
