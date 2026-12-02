//! Bulk Turn on / Turn off (#22): many Skills, in one or more Harnesses, as
//! one [`Plan`], so the whole change is one Activity entry with one Undo.
//!
//! Each Skill is planned by the same planner as its own switch
//! ([`Iskillo::plan_turn`]), so every check a single switch makes applies to
//! it unchanged: the Just-me git guard, Codex's Everywhere-only switches
//! (ADR 0008), Claude Code's folder-name keys and the listing values iskillo
//! never overwrites, OpenCode's last-match rules, the organization's
//! settings, Managed elsewhere, and a change that would also switch another
//! Skill. It plans with the files as the Skills before it leave them (see
//! [`Iskillo::planning_over`]), so the plans add up: each settings file is
//! written once, with every Skill's edits. A Skill that can't be switched is
//! listed with its reason, and one that's already that way is listed apart
//! and not counted.

use crate::folders;
use crate::inventory::Scope;
use crate::plan::{FileWrite, Plan, Sharing};
use crate::turn::Others;
use crate::{Harness, Iskillo, ShownPath, TurnError};
use std::path::{Path, PathBuf};

/// A bulk Turn on / Turn off, planned: the [`Plan`] (apply it with
/// [`Iskillo::apply`]), and what happens to each Skill asked for.
#[derive(Debug, Clone)]
pub struct BulkTurn {
    /// One step per Skill, Harness and file; every file written once.
    pub plan: Plan,
    /// The Skills it changes, in the order asked.
    pub changes: Vec<BulkItem>,
    /// The Skills already that way: nothing to do, so not counted.
    pub unchanged: Vec<BulkItem>,
    /// The Skills it can't change, each with why. Nothing is planned for
    /// them.
    pub skipped: Vec<BulkSkip>,
}

/// One Skill in one Harness, as asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkItem {
    /// What was asked for: its inventory id (or name).
    pub item: String,
    /// Its name, for showing.
    pub name: String,
    pub harness: Harness,
}

/// A Skill a bulk change leaves alone, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkSkip {
    /// What was asked for: its inventory id (or name).
    pub item: String,
    /// Its name, for showing (what was asked for, if there's no such Skill).
    pub name: String,
    pub harness: Harness,
    /// The refusal its own switch would give.
    pub reason: TurnError,
}

impl BulkTurn {
    /// The files it writes that are Shared via git: teammates get the change
    /// when they pull, so the UI asks first.
    pub fn shared_files(&self) -> Vec<ShownPath> {
        let mut files: Vec<ShownPath> = Vec::new();
        for step in &self.plan.steps {
            if step.sharing == Some(Sharing::SharedViaGit) && !files.contains(&step.file) {
                files.push(step.file.clone());
            }
        }
        files
    }
}

impl Iskillo {
    /// Plans turning each Skill in `turns` (its inventory id or name, and a
    /// Harness) on or off in `scope`, as one change. In a Project each saves
    /// the way its Harness does by default there, as its own switch would.
    /// Reads only; apply [`BulkTurn::plan`] with [`Iskillo::apply`]. With
    /// nothing to change, the plan has no files.
    pub fn plan_bulk_turn(&self, turns: &[(String, Harness)], scope: Scope, on: bool) -> BulkTurn {
        // Working out whether a Claude Code change reaches other Skills reads
        // the whole setup twice over, so it's done once, for the whole
        // change, where it reaches only Skills it was asked to change. Where
        // it reaches others, each Skill is planned again with its own switch's
        // check, so the ones that would are listed with why.
        let (bulk, claude_folders) = self.bulk_pass(turns, &scope, on, Others::Later);
        if claude_folders.is_empty() {
            return bulk;
        }
        let project = match &scope {
            Scope::Global => None,
            Scope::Project(folder) => Some(self.project_folder_of(folder).path),
        };
        let own: Vec<&Path> = claude_folders.iter().map(PathBuf::as_path).collect();
        if self
            .claude_code_others(&bulk.plan.files, project.as_deref(), &own)
            .is_empty()
        {
            return bulk;
        }
        self.bulk_pass(turns, &scope, on, Others::Refuse).0
    }

    /// Plans each Skill in `turns` in turn over the files as the ones before
    /// it leave them. Also gives the folders of the Claude Code Skills it
    /// changes.
    fn bulk_pass(
        &self,
        turns: &[(String, Harness)],
        scope: &Scope,
        on: bool,
        others: Others,
    ) -> (BulkTurn, Vec<PathBuf>) {
        let inventory = self.inventory(scope.clone());
        let find = |item: &str, harness: Harness| {
            inventory
                .all_skills()
                .find(|i| i.id == item)
                .or_else(|| {
                    inventory
                        .all_skills()
                        .find(|i| i.name == item && i.entry(harness).is_some())
                })
                .or_else(|| inventory.all_skills().find(|i| i.name == item))
        };

        let mut plan = Plan::default();
        let mut changes = Vec::new();
        let mut unchanged = Vec::new();
        let mut skipped = Vec::new();
        let mut claude_folders = Vec::new();
        let mut asked: Vec<(&str, Harness)> = Vec::new();
        for (item, harness) in turns {
            if asked.contains(&(item.as_str(), *harness)) {
                continue;
            }
            asked.push((item.as_str(), *harness));
            let found = find(item, *harness);
            let one = BulkItem {
                item: item.clone(),
                name: found.map_or_else(|| item.clone(), |i| i.name.clone()),
                harness: *harness,
            };
            // Planned over the files as the Skills before it leave them.
            let view = self.planning_over(plan.files.clone());
            match view.plan_turn_with(item, *harness, scope.clone(), on, None, others) {
                Ok(part) if part.files.iter().all(|f| f.edits.is_empty()) => unchanged.push(one),
                Ok(part) => {
                    add(&mut plan, part);
                    if *harness == Harness::ClaudeCode
                        && let Some(found) = found
                    {
                        claude_folders.push(found.folder.path.clone());
                    }
                    changes.push(one);
                }
                Err(TurnError::AlreadyThere { .. }) => unchanged.push(one),
                Err(reason) => skipped.push(BulkSkip {
                    item: one.item,
                    name: one.name,
                    harness: one.harness,
                    reason,
                }),
            }
        }
        plan.summary = summary(&changes, scope, on);
        let bulk = BulkTurn {
            plan,
            changes,
            unchanged,
            skipped,
        };
        (bulk, claude_folders)
    }
}

/// Adds `part` (one Skill's plan, made over `plan`'s files) to `plan`: its
/// steps and notes, and its files, each written once. A file `plan` already
/// writes keeps the text it was read with and takes `part`'s text after, with
/// `part`'s edits after its own, so Undo reverses them last first.
fn add(plan: &mut Plan, part: Plan) {
    for write in part.files {
        match plan
            .files
            .iter_mut()
            .find(|f| folders::same_place(&f.file.path, &write.file.path))
        {
            Some(planned) => {
                let FileWrite { after, edits, .. } = write;
                planned.after = after;
                planned.edits.extend(edits);
            }
            None => plan.files.push(write),
        }
    }
    plan.steps.extend(part.steps);
    for note in part.notes {
        if !plan.notes.contains(&note) {
            plan.notes.push(note);
        }
    }
}

/// "Turn off 12 skills in Claude Code and Codex everywhere."
fn summary(changes: &[BulkItem], scope: &Scope, on: bool) -> String {
    if changes.is_empty() {
        return "Nothing to change.".to_owned();
    }
    let mut harnesses: Vec<Harness> = changes.iter().map(|c| c.harness).collect();
    harnesses.sort();
    harnesses.dedup();
    let tools: Vec<String> = harnesses.iter().map(Harness::to_string).collect();
    let tools = match tools.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    let count = changes.len();
    let skills = if count == 1 { "skill" } else { "skills" };
    let place = match scope {
        Scope::Global => "everywhere".to_owned(),
        Scope::Project(folder) => format!("in {}", project_name(folder)),
    };
    let turn = if on { "on" } else { "off" };
    format!("Turn {turn} {count} {skills} in {tools} {place}.")
}

fn project_name(folder: &Path) -> String {
    let folder = dunce::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string())
}
