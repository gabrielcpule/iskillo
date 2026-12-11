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
//! written once, with every Skill's edits.
//!
//! What it reports is counted from the setup as the change found it: a Skill
//! asked for that starts the other way is one it changes, even when an
//! earlier Skill's setting already switches it (OpenCode and Claude Code know
//! Skills by their folder names, so two can share one); one that starts that
//! way isn't counted; one that can't be switched is listed with its reason;
//! and every Skill not asked for whose state the change would change is named
//! in [`BulkTurn::also`].
//!
//! The setup is read once for the whole change: each Skill's planner finds
//! its Item in the inventory as the change found it, and whether the change
//! reaches Skills not asked for is worked out once, for the whole change.
//! Where it reaches one in Claude Code (which a single switch refuses), only
//! the Skills asked for that Claude Code knows by one of its names are
//! planned again with their own switch's check, which allows reaching other
//! Skills asked for, so those that would reach one not asked for are listed
//! with why.

use crate::folders;
use crate::install::{InstallConflict, StateChanged, conflicts_of};
use crate::inventory::{Inventory, Item, Scope, State};
use crate::plan::{FileWrite, Plan, Sharing, Step};
use crate::turn::{ClaudeKeys, Others};
use crate::{Harness, Iskillo, ShownPath, TurnError};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A bulk Turn on / Turn off, planned: the [`Plan`] (apply it with
/// [`Iskillo::apply`]), and what happens to each Skill asked for.
#[derive(Debug, Clone)]
pub struct BulkTurn {
    /// One step per Skill, Harness and file; every file written once.
    pub plan: Plan,
    /// The Skills asked for that it changes, in the order asked.
    pub changes: Vec<BulkItem>,
    /// The Skills asked for that were already that way: not counted.
    pub unchanged: Vec<BulkItem>,
    /// The Skills asked for that it can't change, each with why. Nothing is
    /// planned for them.
    pub skipped: Vec<BulkSkip>,
    /// Skills not asked for whose state it changes too, per AI tool, way and
    /// place (an AI tool that knows them by the same name as one asked for).
    pub also: Vec<InstallConflict>,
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

/// One Skill asked for, with its Item as the change found it.
struct Asked<'a> {
    item: &'a str,
    harness: Harness,
    sharing: Option<Sharing>,
    found: Option<&'a Item>,
}

/// What became of one Skill asked for, in one pass.
enum Outcome {
    /// Its own plan changes something; with its plan's steps.
    Changes(Vec<Step>),
    /// Its plan changes nothing, though it started the other way: an earlier
    /// Skill's setting switches it too (confirmed afterwards; otherwise it's
    /// skipped as [`TurnError::NothingToChange`]); with its plan's steps.
    SwitchedByAnother(Vec<Step>),
    Unchanged,
    Skipped(TurnError),
}

impl Iskillo {
    /// Plans turning each Skill in `turns` (its inventory id or name, and a
    /// Harness) on or off in `scope`, as one change. In a Project each saves
    /// the way its Harness does by default there, as its own switch would.
    /// Skills asked for together that an AI tool knows by one name change
    /// together; a Claude Code Skill whose switch would also switch one not
    /// asked for is skipped with [`TurnError::SameNameAsOthers`], as its own
    /// switch would be, and a change in another AI tool that reaches Skills
    /// not asked for names them in [`BulkTurn::also`]. Reads only; apply
    /// [`BulkTurn::plan`] with [`Iskillo::apply`]. With nothing to change,
    /// the plan has no files.
    pub fn plan_bulk_turn(&self, turns: &[(String, Harness)], scope: Scope, on: bool) -> BulkTurn {
        let turns: Vec<(String, Harness, Option<Sharing>)> =
            turns.iter().map(|(i, h)| (i.clone(), *h, None)).collect();
        self.plan_bulk_turn_as(&turns, scope, on)
    }

    /// Like [`Iskillo::plan_bulk_turn`], each Skill saved in a Project as its
    /// `Some(sharing)` says (see [`Iskillo::plan_turn_as`]), or its AI tool's
    /// default with `None`.
    pub fn plan_bulk_turn_as(
        &self,
        turns: &[(String, Harness, Option<Sharing>)],
        scope: Scope,
        on: bool,
    ) -> BulkTurn {
        let started = Arc::new(self.inventory(scope.clone()));
        let mut asked: Vec<Asked> = Vec::new();
        for (item, harness, sharing) in turns {
            if asked
                .iter()
                .any(|a| a.item == item && a.harness == *harness)
            {
                continue;
            }
            asked.push(Asked {
                item,
                harness: *harness,
                sharing: *sharing,
                found: find(&started, item, *harness),
            });
        }
        let wanted = if on { State::On } else { State::Off };
        // The Claude Code Skills asked for that start the other way: their
        // switches may reach each other, and that's asked for.
        let together: Vec<PathBuf> = asked
            .iter()
            .filter(|a| a.harness == Harness::ClaudeCode)
            .filter_map(|a| a.found)
            .filter(|item| {
                item.entry(Harness::ClaudeCode)
                    .is_some_and(|e| e.state != wanted)
            })
            .map(|item| item.folder.path.clone())
            .collect();
        let project = match &scope {
            Scope::Global => None,
            Scope::Project(folder) => Some(self.project_folder_of(folder).path),
        };

        let mut checked = vec![false; asked.len()];
        loop {
            let (mut bulk, outcomes) =
                self.bulk_pass(&asked, &scope, on, &started, &checked, &together);
            let except: Vec<(Harness, &Path)> = asked
                .iter()
                .zip(&outcomes)
                .filter(|(_, o)| matches!(o, Outcome::Changes(_)))
                .filter_map(|(a, _)| a.found.map(|i| (a.harness, i.folder.path.as_path())))
                .collect();
            let changed = self.states_changed(&bulk.plan.files, project.as_deref(), &except);
            // A Skill asked for that an earlier one switches is a change to
            // it, not to one not asked for.
            let switched = |c: &StateChanged| {
                asked.iter().zip(&outcomes).any(|(a, o)| {
                    matches!(o, Outcome::SwitchedByAnother(_))
                        && a.harness == c.harness
                        && a.found.is_some_and(|i| i.folder.path == c.folder)
                })
            };
            let others: Vec<StateChanged> =
                changed.iter().filter(|c| !switched(c)).cloned().collect();
            let claude: Vec<&StateChanged> = others
                .iter()
                .filter(|c| c.harness == Harness::ClaudeCode)
                .collect();
            if claude.is_empty() || checked.iter().all(|c| *c) {
                settle(&mut bulk, &asked, &outcomes, &changed, &scope, on);
                bulk.also = conflicts_of(&others);
                return bulk;
            }
            // Check on their own the Claude Code Skills asked for that
            // Claude Code knows by a name of one it would reach; if none is,
            // every one.
            let keys: Vec<&String> = claude.iter().flat_map(|c| &c.keys).collect();
            let mut more = false;
            for (a, check) in asked.iter().zip(checked.iter_mut()) {
                if *check || a.harness != Harness::ClaudeCode {
                    continue;
                }
                let Some(item) = a.found else { continue };
                let Some(entry) = item.entry(Harness::ClaudeCode) else {
                    continue;
                };
                if ClaudeKeys::of(item, entry)
                    .all()
                    .iter()
                    .any(|k| keys.contains(&k))
                {
                    *check = true;
                    more = true;
                }
            }
            if !more {
                checked.iter_mut().for_each(|c| *c = true);
            }
        }
    }

    /// Plans each Skill in `asked` in turn over the files as the ones before
    /// it leave them, each found in `started`. Those `checked` get their own
    /// switch's check on reaching other Skills (allowing those in
    /// `together`).
    fn bulk_pass(
        &self,
        asked: &[Asked],
        scope: &Scope,
        on: bool,
        started: &Arc<Inventory>,
        checked: &[bool],
        together: &[PathBuf],
    ) -> (BulkTurn, Vec<Outcome>) {
        let mut plan = Plan::default();
        let mut outcomes = Vec::new();
        for (a, check) in asked.iter().zip(checked) {
            let others = if *check {
                Others::RefuseBut(together)
            } else {
                Others::Later
            };
            let view = self.planning_over(plan.files.clone(), Some(Arc::clone(started)));
            let outcome = match view.plan_turn_with(
                a.item,
                a.harness,
                scope.clone(),
                on,
                a.sharing,
                others,
            ) {
                Ok(part) => {
                    let edits = part.files.iter().any(|f| !f.edits.is_empty());
                    let steps = part.steps.clone();
                    add(&mut plan, part);
                    if edits {
                        Outcome::Changes(steps)
                    } else {
                        Outcome::SwitchedByAnother(steps)
                    }
                }
                Err(TurnError::AlreadyThere { .. }) => Outcome::Unchanged,
                Err(reason) => Outcome::Skipped(reason),
            };
            outcomes.push(outcome);
        }
        let bulk = BulkTurn {
            plan,
            changes: Vec::new(),
            unchanged: Vec::new(),
            skipped: Vec::new(),
            also: Vec::new(),
        };
        (bulk, outcomes)
    }
}

/// Sorts the Skills asked for into `bulk`'s changes, unchanged and skipped,
/// and words its summary. A Skill another one's setting was to switch counts
/// as a change only if `changed` (the states the plan changes) has it;
/// otherwise its steps go, except those a Skill that does change shares
/// (two Skills can have one name, and so one step).
fn settle(
    bulk: &mut BulkTurn,
    asked: &[Asked],
    outcomes: &[Outcome],
    changed: &[StateChanged],
    scope: &Scope,
    on: bool,
) {
    let confirmed = |a: &Asked| {
        a.found.is_some_and(|i| {
            changed
                .iter()
                .any(|c| c.harness == a.harness && c.folder == i.folder.path)
        })
    };
    let mut kept: Vec<&Step> = Vec::new();
    let mut dropped: Vec<&Step> = Vec::new();
    for (a, outcome) in asked.iter().zip(outcomes) {
        match outcome {
            Outcome::Changes(steps) => kept.extend(steps),
            Outcome::SwitchedByAnother(steps) if confirmed(a) => kept.extend(steps),
            Outcome::SwitchedByAnother(steps) => dropped.extend(steps),
            _ => {}
        }
    }
    bulk.plan
        .steps
        .retain(|s| !dropped.contains(&s) || kept.contains(&s));
    for (a, outcome) in asked.iter().zip(outcomes) {
        let one = BulkItem {
            item: a.item.to_owned(),
            name: a
                .found
                .map_or_else(|| a.item.to_owned(), |i| i.name.clone()),
            harness: a.harness,
        };
        match outcome {
            Outcome::Changes(_) => bulk.changes.push(one),
            Outcome::SwitchedByAnother(_) if confirmed(a) => bulk.changes.push(one),
            // It started the other way, but its switch edits nothing and no
            // other Skill's setting switches it: its own switch's refusal
            // (#57), not "already that way".
            Outcome::SwitchedByAnother(_) => bulk.skipped.push(BulkSkip {
                reason: TurnError::NothingToChange {
                    item: one.name.clone(),
                    harness: one.harness,
                    on,
                },
                item: one.item,
                name: one.name,
                harness: one.harness,
            }),
            Outcome::Unchanged => bulk.unchanged.push(one),
            Outcome::Skipped(reason) => bulk.skipped.push(BulkSkip {
                item: one.item,
                name: one.name,
                harness: one.harness,
                reason: reason.clone(),
            }),
        }
    }
    bulk.plan.summary = summary(&bulk.changes, scope, on);
}

/// The Skill `item` (its inventory id or name) in `inventory`, preferring
/// one `harness` sees, as its own switch finds it.
fn find<'a>(inventory: &'a Inventory, item: &str, harness: Harness) -> Option<&'a Item> {
    inventory
        .all_skills()
        .find(|i| i.id == item)
        .or_else(|| {
            inventory
                .all_skills()
                .find(|i| i.name == item && i.entry(harness).is_some())
        })
        .or_else(|| inventory.all_skills().find(|i| i.name == item))
}

/// Adds `part` (one Skill's plan, made over `plan`'s files) to `plan`: its
/// steps and notes, each once, and the files it changes, each written once.
/// A file `plan` already writes keeps the text it was read with and takes
/// `part`'s text after, with `part`'s edits after its own, so Undo reverses
/// them last first.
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
            None if write.edits.is_empty() => {}
            None => plan.files.push(write),
        }
    }
    for step in part.steps {
        if !plan.steps.contains(&step) {
            plan.steps.push(step);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{HarnessEntry, ItemKind, Placement};
    use crate::plan::Change;

    fn item(id: &str, folder: &str) -> Item {
        let seen = ShownPath {
            path: PathBuf::from("skills").join(folder),
            shown: folder.to_owned(),
        };
        Item {
            id: id.to_owned(),
            kind: ItemKind::Skill,
            name: "alpha".to_owned(),
            description: None,
            category: None,
            folder: seen.clone(),
            harnesses: vec![HarnessEntry {
                harness: Harness::ClaudeCode,
                state: State::On,
                placement: Placement::Native,
                seen_at: vec![seen],
                project: None,
                listing: None,
                no_switch: None,
                library_gone: false,
            }],
            unseen: Vec::new(),
        }
    }

    #[test]
    fn a_skill_another_was_to_switch_that_stays_as_it_was_takes_only_its_own_steps_away() {
        // Two Skills named alike: the first changes; the second, which the
        // first's setting was to switch, doesn't after all.
        let (first, second) = (
            item("folder/alpha", "alpha"),
            item("folder/alpha-2", "alpha-2"),
        );
        let step = Step {
            harness: Some(Harness::ClaudeCode),
            change: Change::TurnOff {
                item: "alpha".to_owned(),
            },
            file: ShownPath {
                path: PathBuf::from("settings.json"),
                shown: "settings.json".to_owned(),
            },
            sharing: None,
            project: None,
            kind: ItemKind::Skill,
        };
        let asked = [&first, &second].map(|i| Asked {
            item: &i.id,
            harness: Harness::ClaudeCode,
            sharing: None,
            found: Some(i),
        });
        let outcomes = [
            Outcome::Changes(vec![step.clone()]),
            Outcome::SwitchedByAnother(vec![step.clone()]),
        ];
        let mut bulk = BulkTurn {
            plan: Plan {
                steps: vec![step.clone()],
                ..Plan::default()
            },
            changes: Vec::new(),
            unchanged: Vec::new(),
            skipped: Vec::new(),
            also: Vec::new(),
        };

        settle(&mut bulk, &asked, &outcomes, &[], &Scope::Global, false);

        assert_eq!(bulk.plan.steps, vec![step], "the first's step stays");
        assert_eq!(bulk.changes.len(), 1);
        assert!(bulk.unchanged.is_empty());
        // Its switch edits nothing and nothing switches it: its own
        // switch's refusal (#57).
        assert!(matches!(
            &bulk.skipped[..],
            [skip] if skip.item == "folder/alpha-2"
                && matches!(skip.reason, TurnError::NothingToChange { on: false, .. })
        ));
    }
}
