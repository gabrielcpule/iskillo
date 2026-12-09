//! Make available in Codex (#37): let Codex use Skills another installer
//! (Orchestra) keeps where Codex doesn't look.
//!
//! Orchestra stores its Skills in `~/.orchestra/skills/<category>/<skill>`
//! and links them into Claude Code's and OpenCode's own Skills folders, never
//! into a folder Codex reads, so Codex can't see them. Making one available
//! links its folder, where its owner keeps it, into `~/.codex/skills`: no
//! move and no copy, so the owner keeps updating it.
//!
//! Where, verified from the primary sources (December 2026):
//!
//! - Codex reads Skills from `$CODEX_HOME/skills` ("Deprecated user skills
//!   location (`$CODEX_HOME/skills`), kept for backward compatibility") and
//!   `$HOME/.agents/skills`, both User scope (`roots_from_layer_stack` in
//!   `codex-rs/ext/skills/src/host_roots.rs`, openai/codex at
//!   `aa7be69374b9e49cf1937981a081f26e234a51eb`). In User scope it follows
//!   links to folders (`DirectorySymlinkPolicy::Follow` in
//!   `codex-rs/ext/skills/src/loader/host.rs`); its walk tells a link by
//!   `symlink_metadata(..).is_symlink()` and then reads what it leads to
//!   (`walk_metadata` in `codex-rs/exec-server/src/local_file_system.rs`),
//!   which Rust also says of a junction on Windows (a name-surrogate reparse
//!   point). A link whose folder is gone is reported as a scan warning
//!   ("failed to scan skill path"), so leaving one behind isn't harmless.
//! - `npx skills` (vercel-labs/skills at
//!   `71e158fd4abf3aa2f1c9d51d06e83d74a1cfa862`) installs Codex's Skills into
//!   `~/.agents/skills`, the Library (`codex.globalSkillsDir` in
//!   `src/agents/definitions.ts`); no agent's global folder is
//!   `~/.codex/skills` (it's only among `LEGACY_AGENT_PROJECT_SKILL_DIRS`,
//!   folders it searches inside a repository it installs *from*). Its lock
//!   (`src/lock/global.ts`, `SkillLockFile.skills`) records what it installed
//!   by name, and its `list` reads the Library: an untracked folder there
//!   would show up as a Skill it doesn't know. So the link goes into
//!   `~/.codex/skills`, never the Library (ADR 0001), and is refused when
//!   that folder is (a link to) the Library.
//!
//! What a change does, in one plan and one Activity entry:
//!
//! - makes `~/.codex/skills` if Codex has none
//!   ([`FolderWrite::MakeFolder`]);
//! - links each Skill's real folder in as `~/.codex/skills/<folder name>`
//!   ([`FolderWrite::AddLink`], a junction on Windows);
//! - turns each one off in Codex with Codex's own switch, a
//!   `[[skills.config]]` path rule for its `SKILL.md` (ADR 0002), written
//!   before the link, so it never shows up on;
//! - records each link in iskillo's data folder ([`MADE_AVAILABLE_FILE`]),
//!   a quiet write the steps don't show, which its Undo puts back too.
//!
//! The record is how iskillo tells a link it made from one someone else
//! made. When the owner uninstalls the Skill (iskillo can't see that happen:
//! Orchestra runs on its own), the link is left leading nowhere; Check my
//! setup's broken-link Finding for it then offers a fix, only for a link the
//! record says iskillo made and that still holds exactly what it made it
//! with: remove the link, drop Codex's switch for the Skill that's gone and
//! the record ([`Iskillo::plan_remove_made_available`]). Any plan that
//! removes a recorded link (an Uninstall too) drops its record in the same
//! plan. Nothing in the record is needed for Codex to work: deleting
//! iskillo's data folder leaves the links working (ADR 0004).

use crate::detail::Installer;
use crate::detect::join;
use crate::folders;
use crate::install::InstallConflict;
use crate::inventory::{Item, Scope, Source, UnseenReason};
use crate::library;
use crate::plan::{Change, FileWrite, FolderWrite, Plan, Step};
use crate::turn::{Edited, codex_switch_into, drop_codex_path_rules};
use crate::writes::WriteError;
use crate::{ActivityEntry, Format, Harness, Iskillo, ShownPath, TurnError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The file in iskillo's data folder that records the links Make available
/// made: `{"codex": {"<link>": {"skill", "target", "installer"}}}`, each
/// link and target an absolute path.
pub const MADE_AVAILABLE_FILE: &str = "made-available.json";

/// The record's key for links in Codex's own Skills folder.
const CODEX_KEY: &str = "codex";

/// Codex's own Skills folder, relative to the home.
const CODEX_SKILLS: &str = ".codex/skills";

/// Making Skills available in Codex, worked out but not yet made.
/// Serialized without any file's contents, and never deserialized (see
/// [`crate::plan`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeAvailable {
    /// The Skills asked for, by inventory id, as given: planned again from
    /// these when the change is made.
    pub asked: Vec<String>,
    /// The Skills it makes available.
    pub skills: Vec<MadeAvailableSkill>,
    /// The Skills asked for that it leaves alone, and why.
    pub skipped: Vec<MakeAvailableSkip>,
    /// The steps and the exact writes.
    pub plan: Plan,
}

/// One Skill a change makes available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeAvailableSkill {
    pub item_id: String,
    pub name: String,
    /// The link it makes in Codex's own Skills folder.
    pub link: ShownPath,
    /// The folder it links to, where its owner keeps it.
    pub folder: ShownPath,
    pub installer: Installer,
}

/// One Skill asked for that a change leaves alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeAvailableSkip {
    pub item_id: String,
    pub reason: CantMakeAvailable,
}

/// Why one Skill can't be made available in Codex. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CantMakeAvailable {
    #[error("there's no skill {item}")]
    #[serde(rename_all = "camelCase")]
    NotFound { item: String },
    #[error("Codex already sees {item}")]
    #[serde(rename_all = "camelCase")]
    AlreadyInCodex { item: String },
    /// Only Skills another installer keeps where Codex doesn't look are
    /// made available: a Library Skill is in Codex already, a Plugin's comes
    /// with its Plugin, and a folder of the user's own can be moved.
    #[error("{item} isn't a skill another installer keeps where Codex doesn't look")]
    #[serde(rename_all = "camelCase")]
    NotAnotherInstallers { item: String },
    #[error("something is already at {}, so {item} wasn't linked there", .at.shown)]
    #[serde(rename_all = "camelCase")]
    InTheWay { item: String, at: ShownPath },
    #[error("{item} and {other} have the same folder name, so only one can be linked into Codex")]
    #[serde(rename_all = "camelCase")]
    SameFolderName { item: String, other: String },
}

/// Why making Skills available couldn't be planned or made. Nothing was
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MakeAvailableError {
    #[error("Codex isn't on this computer")]
    CodexNotOnMachine,
    #[error(
        "{} is the skills library, so a link there would be a skill `npx skills` doesn't know. Nothing was changed.",
        .folder.shown
    )]
    CodexFolderIsTheLibrary { folder: ShownPath },
    #[error("{} isn't a folder, so nothing can be linked into it. Nothing was changed.", .folder.shown)]
    CodexFolderUnusable { folder: ShownPath },
    #[error("{0} Nothing was changed.")]
    Skill(CantMakeAvailable),
    #[error("no skill was asked for")]
    NothingAsked,
    #[error("it would also turn other skills on or off. Nothing was changed.")]
    WouldChangeOthers { conflicts: Vec<InstallConflict> },
    #[error("couldn't read {file}: {reason}")]
    Unreadable { file: String, reason: String },
    #[error("{file} changed after this was planned, so nothing was changed. Look again and retry.")]
    ChangedSincePlanned { file: String },
    /// The setup changed after the preview was shown, so the same Skills
    /// would now be made available differently (or not at all).
    #[error(
        "Your setup changed after this was shown, so nothing was made available. Look again and retry."
    )]
    SetupChangedSincePlanned,
    #[error(transparent)]
    Write(WriteError),
}

impl From<WriteError> for MakeAvailableError {
    fn from(error: WriteError) -> Self {
        match error {
            WriteError::ChangedSincePlanned { file } => {
                MakeAvailableError::ChangedSincePlanned { file }
            }
            other => MakeAvailableError::Write(other),
        }
    }
}

impl From<TurnError> for MakeAvailableError {
    fn from(error: TurnError) -> Self {
        match error {
            TurnError::SettingsUnreadable { file, reason } => {
                MakeAvailableError::Unreadable { file, reason }
            }
            other => MakeAvailableError::Unreadable {
                file: "Codex's settings".to_owned(),
                reason: other.to_string(),
            },
        }
    }
}

/// One link Make available made, as iskillo's data folder records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeAvailableLink {
    pub harness: Harness,
    pub link: ShownPath,
    /// What iskillo made it with, exactly.
    pub target: PathBuf,
    /// The Skill's name.
    pub skill: String,
}

#[derive(Debug, Deserialize)]
struct RecordEntry {
    skill: String,
    target: PathBuf,
}

impl Iskillo {
    /// Plans making the Skills `items` (inventory ids or names) available in
    /// Codex: each linked from where its owner keeps it into
    /// `~/.codex/skills`, turned off there, and recorded. Skills that can't
    /// be are skipped, saying why; refused when none can. Reads only; make
    /// it with [`Iskillo::make_available`].
    pub fn plan_make_available(
        &self,
        items: &[String],
    ) -> Result<MakeAvailable, MakeAvailableError> {
        if items.is_empty() {
            return Err(MakeAvailableError::NothingAsked);
        }
        let home = self.home().to_path_buf();
        let inventory = self.inventory(Scope::Global);
        if !inventory.harnesses.contains(&Harness::Codex) {
            return Err(MakeAvailableError::CodexNotOnMachine);
        }
        let codex_skills = self.shown(join(&home, CODEX_SKILLS));
        if folders::same_place(&codex_skills.path, &join(&home, library::FOLDER)) {
            return Err(MakeAvailableError::CodexFolderIsTheLibrary {
                folder: codex_skills,
            });
        }
        let make_folder = !folders::exists(&codex_skills.path);
        if !make_folder && !codex_skills.path.is_dir() {
            return Err(MakeAvailableError::CodexFolderUnusable {
                folder: codex_skills,
            });
        }

        let mut skills: Vec<(MadeAvailableSkill, &Item)> = Vec::new();
        let mut skipped = Vec::new();
        for asked in items {
            match self.can_make_available(&inventory, asked, &codex_skills.path) {
                Ok((item, link)) => {
                    let link = self.shown(link);
                    if let Some((other, _)) = skills.iter().find(|(s, _)| s.link.path == link.path)
                    {
                        skipped.push(MakeAvailableSkip {
                            item_id: item.id.clone(),
                            reason: CantMakeAvailable::SameFolderName {
                                item: item.name.clone(),
                                other: other.name.clone(),
                            },
                        });
                        continue;
                    }
                    if skills.iter().any(|(s, _)| s.item_id == item.id) {
                        continue;
                    }
                    skills.push((
                        MadeAvailableSkill {
                            item_id: item.id.clone(),
                            name: item.name.clone(),
                            link,
                            folder: item.folder.clone(),
                            installer: Installer::Orchestra,
                        },
                        item,
                    ));
                }
                Err(reason) => skipped.push(MakeAvailableSkip {
                    item_id: asked.clone(),
                    reason,
                }),
            }
        }
        if skills.is_empty() {
            let first = skipped.into_iter().next().map(|skip| skip.reason);
            return Err(first.map_or(MakeAvailableError::NothingAsked, MakeAvailableError::Skill));
        }

        let mut plan = Plan::default();
        if make_folder {
            plan.folders.push(FolderWrite::MakeFolder {
                at: codex_skills.clone(),
            });
        }
        let mut codex = self.open_edited(self.codex_file(), Format::Toml, None)?;
        let mut record = self.record_edited()?;
        for (skill, item) in &skills {
            plan.folders.push(FolderWrite::AddLink {
                at: skill.link.clone(),
                target: item.folder.path.clone(),
            });
            plan.steps.push(step(
                Change::Link {
                    item: skill.name.clone(),
                },
                skill.link.clone(),
            ));
            codex_switch_into(&mut codex, item, false)?;
            plan.steps.push(step(
                Change::TurnOff {
                    item: skill.name.clone(),
                },
                codex.file.clone(),
            ));
            record_link(
                &mut record,
                &skill.link.path,
                Some((&skill.name, &item.folder.path)),
            )?;
        }
        plan.files.push(file_write(&codex));
        if !record.edits.is_empty() {
            plan.files.push(file_write(&record));
        }
        let conflicts = self.others_changed(&plan.files, None, &[]);
        if !conflicts.is_empty() {
            return Err(MakeAvailableError::WouldChangeOthers { conflicts });
        }
        plan.summary = match skills.as_slice() {
            [(only, _)] => format!(
                "Make {} available in Codex, kept off there. Orchestra still owns and updates it.",
                only.name
            ),
            many => format!(
                "Make {} skills available in Codex, kept off there. Orchestra still owns and updates them.",
                many.len()
            ),
        };
        Ok(MakeAvailable {
            asked: items.to_vec(),
            skills: skills.into_iter().map(|(skill, _)| skill).collect(),
            skipped,
            plan,
        })
    }

    /// Makes exactly what `shown` (from [`Iskillo::plan_make_available`])
    /// says: plans it again under the data folder's lock and refuses,
    /// changing nothing, if that makes a different change. Returns the one
    /// Activity entry, whose Undo removes the links, the switches and the
    /// record again.
    pub fn make_available(
        &self,
        shown: &MakeAvailable,
    ) -> Result<ActivityEntry, MakeAvailableError> {
        let writing = self.start_writing()?;
        let fresh = self.plan_make_available(&shown.asked)?;
        if !fresh.plan.same_change_as(&shown.plan) {
            return Err(MakeAvailableError::SetupChangedSincePlanned);
        }
        Ok(self.apply_holding(&writing, &fresh.plan)?)
    }

    /// The links Make available made, as iskillo's data folder records
    /// them, whether or not each is still there. Reads only.
    pub fn made_available(&self) -> Vec<MadeAvailableLink> {
        let Ok(text) = crate::read::settings(&self.record_file()) else {
            return Vec::new();
        };
        let Ok(Value::Object(top)) = crate::parse::json::<Value>(&text) else {
            return Vec::new();
        };
        let Some(Value::Object(codex)) = top.get(CODEX_KEY) else {
            return Vec::new();
        };
        let mut links: Vec<MadeAvailableLink> = codex
            .iter()
            .filter_map(|(link, entry)| {
                let entry: RecordEntry = crate::parse::json_value(entry.clone()).ok()?;
                Some(MadeAvailableLink {
                    harness: Harness::Codex,
                    link: self.shown(PathBuf::from(link)),
                    target: entry.target,
                    skill: entry.skill,
                })
            })
            .collect();
        links.sort_by(|a, b| a.link.path.cmp(&b.link.path));
        links
    }

    /// The recorded link at `link` while it's still exactly what iskillo made
    /// it with and its folder is gone: the owner uninstalled the Skill.
    pub(crate) fn made_available_and_gone(&self, link: &Path) -> Option<MadeAvailableLink> {
        let now = folders::link_target(link).ok()?;
        // A junction's stored target is spelled its own way on Windows.
        let same = |made: &Path| now == made || dunce::simplified(&now) == dunce::simplified(made);
        self.made_available().into_iter().find(|made| {
            same_link(&made.link.path, link)
                && folders::is_link(link)
                && same(&made.target)
                && !folders::exists(&made.target)
        })
    }

    /// Plans removing the link Make available made at `link`, now that its
    /// owner uninstalled the Skill and it leads nowhere: the link, Codex's
    /// switches for that Skill's `SKILL.md` (about nothing now) and its
    /// record, as one change. Refused (`None`) unless the record says iskillo
    /// made it and it still holds exactly that. Reads only.
    pub(crate) fn plan_remove_made_available(&self, link: &Path) -> Option<Plan> {
        let made = self.made_available_and_gone(link)?;
        let mut plan = Plan::default();
        // Exactly what the link holds now, which removing it checks.
        plan.folders.push(FolderWrite::RemoveLink {
            at: made.link.clone(),
            target: folders::link_target(link).ok()?,
        });
        plan.steps.push(step(
            Change::Unlink {
                item: made.skill.clone(),
            },
            made.link.clone(),
        ));
        let mut codex = self
            .open_edited(self.codex_file(), Format::Toml, None)
            .ok()?;
        let gone = Item {
            id: String::new(),
            kind: crate::inventory::ItemKind::Skill,
            name: made.skill.clone(),
            description: None,
            category: None,
            folder: self.shown(made.target.clone()),
            harnesses: Vec::new(),
            unseen: Vec::new(),
        };
        drop_codex_path_rules(&mut codex, &gone, false).ok()?;
        if !codex.edits.is_empty() {
            plan.steps.push(step(
                Change::ClearSetting {
                    item: made.skill.clone(),
                },
                codex.file.clone(),
            ));
            plan.files.push(file_write(&codex));
        }
        let mut record = self.record_edited().ok()?;
        record_link(&mut record, &made.link.path, None).ok()?;
        if !record.edits.is_empty() {
            plan.files.push(file_write(&record));
        }
        plan.summary = format!(
            "Remove the link to {} in Codex's skills folder: its owner uninstalled it.",
            made.skill
        );
        Some(plan)
    }

    /// The record's write dropping every recorded link that `removed` (links
    /// a plan removes) names, or `None` when it names none. Uninstall adds it
    /// to its plan, so a link it removes leaves no record behind.
    pub(crate) fn record_without(&self, removed: &[&Path]) -> Option<FileWrite> {
        let recorded = self.made_available();
        let mut record = self.record_edited().ok()?;
        for made in recorded {
            if removed.iter().any(|at| same_link(&made.link.path, at)) {
                record_link(&mut record, &made.link.path, None).ok()?;
            }
        }
        (!record.edits.is_empty()).then(|| file_write(&record))
    }

    fn record_file(&self) -> PathBuf {
        self.data_dir().join(MADE_AVAILABLE_FILE)
    }

    /// The record, opened for editing as a quiet write (no step shows it).
    fn record_edited(&self) -> Result<Edited, MakeAvailableError> {
        let file = self.shown(self.record_file());
        let mut edited = self.open_edited(file, Format::Json, None)?;
        edited.quiet = true;
        Ok(edited)
    }

    /// The Skill `asked` and where its link in `codex_skills` goes, when
    /// it can be made available.
    fn can_make_available<'a>(
        &self,
        inventory: &'a crate::Inventory,
        asked: &str,
        codex_skills: &Path,
    ) -> Result<(&'a Item, PathBuf), CantMakeAvailable> {
        let found = inventory
            .skills
            .iter()
            .flat_map(|group| group.items.iter().map(move |item| (group, item)));
        let (group, item) = found
            .clone()
            .find(|(_, item)| item.id == asked)
            .or_else(|| found.clone().find(|(_, item)| item.name == asked))
            .ok_or_else(|| CantMakeAvailable::NotFound {
                item: asked.to_owned(),
            })?;
        if item.entry(Harness::Codex).is_some() {
            return Err(CantMakeAvailable::AlreadyInCodex {
                item: item.name.clone(),
            });
        }
        let unseen_orchestra = item.unseen.iter().any(|unseen| {
            unseen.harness == Harness::Codex && unseen.reason == UnseenReason::OrchestraFolder
        });
        if group.source != Source::Orchestra || !unseen_orchestra || !item.folder.path.is_dir() {
            return Err(CantMakeAvailable::NotAnotherInstallers {
                item: item.name.clone(),
            });
        }
        let name = item.folder.path.file_name().ok_or_else(|| {
            CantMakeAvailable::NotAnotherInstallers {
                item: item.name.clone(),
            }
        })?;
        let link = codex_skills.join(name);
        if folders::exists(&link) {
            return Err(CantMakeAvailable::InTheWay {
                item: item.name.clone(),
                at: self.shown(link),
            });
        }
        Ok((item, link))
    }
}

fn step(change: Change, file: ShownPath) -> Step {
    Step {
        harness: Some(Harness::Codex),
        change,
        file,
        sharing: None,
        project: None,
        kind: crate::inventory::ItemKind::Skill,
    }
}

/// Records the link at `link` as made for the Skill `made` (its name and
/// the folder it leads to), or drops it with `None`.
fn record_link(
    record: &mut Edited,
    link: &Path,
    made: Option<(&str, &Path)>,
) -> Result<(), MakeAvailableError> {
    let path = vec![CODEX_KEY.to_owned(), link.to_string_lossy().into_owned()];
    let value = made.map(|(skill, target)| {
        json!({
            "skill": skill,
            "target": target.to_string_lossy(),
            "installer": "orchestra",
        })
    });
    let edit = record
        .doc
        .set(&path, value)
        .map_err(|reason| MakeAvailableError::Unreadable {
            file: record.file.shown.clone(),
            reason,
        })?;
    record.edits.extend(edit);
    Ok(())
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

/// Whether `a` and `b` name the same link however the home was reached
/// (`/home` may be a link to `/usr/home`, or automounted): the same name in
/// the same real folder. The link itself is never followed.
fn same_link(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let real_parent = |path: &Path| {
        path.parent()
            .and_then(|parent| dunce::canonicalize(parent).ok())
    };
    a.file_name() == b.file_name()
        && a.file_name().is_some()
        && matches!((real_parent(a), real_parent(b)), (Some(x), Some(y)) if x == y)
}
