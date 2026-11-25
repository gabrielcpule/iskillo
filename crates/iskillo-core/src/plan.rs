//! Plans: what a change will do, worked out before anything is written.
//!
//! Every operation that changes files comes in two steps. A `plan_*` method
//! reads the files and returns a [`Plan`]: an outcome summary, the list of
//! steps (Harness, change, file, sharing) the UI shows under "What will
//! happen", and the exact text each file will have afterwards.
//! [`Iskillo::apply`](crate::Iskillo::apply) then performs exactly that plan
//! through the safe-write pipeline, or nothing at all.

use crate::config_doc::{Format, KeyEdit};
use crate::inventory::ItemKind;
use crate::{Harness, ShownPath};
use serde::{Deserialize, Serialize};

/// A change worked out but not yet made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The outcome in one plain sentence, such as "Turn off chart-maker in
    /// Claude Code everywhere." (English, for the command line; the UI words
    /// it from [`Plan::steps`].)
    pub summary: String,
    /// One step per Harness, change and file, in order.
    pub steps: Vec<Step>,
    /// Exactly what apply writes: each file's text as it was read when
    /// planning, and the text it will have afterwards.
    pub files: Vec<FileWrite>,
    /// For a plan that undoes an Activity entry, that entry's id. Applying it
    /// marks the entry undone instead of adding a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<u64>,
}

impl Plan {
    /// The Harness whose file is shown as `file` in this plan, for wording a
    /// refusal about that file.
    pub fn harness_of(&self, file: &str) -> Option<Harness> {
        self.steps
            .iter()
            .find(|step| step.file.shown == file)
            .map(|step| step.harness)
    }

    /// Whether `other` makes exactly the change this plan makes: the same
    /// steps, and the same keys of the same files going from the same values
    /// to the same values. The rest of each file's text may differ, so an
    /// outside edit elsewhere in a file doesn't count.
    pub(crate) fn same_change_as(&self, other: &Plan) -> bool {
        let same_edit = |a: &KeyEdit, b: &KeyEdit| {
            a.path == b.path
                && a.before == b.before
                && a.after == b.after
                && a.element.is_some() == b.element.is_some()
        };
        self.steps == other.steps
            && self.undoes == other.undoes
            && self.files.len() == other.files.len()
            && self.files.iter().zip(&other.files).all(|(a, b)| {
                a.file == b.file
                    && a.format == b.format
                    && a.before.is_some() == b.before.is_some()
                    && a.edits.len() == b.edits.len()
                    && a.edits.iter().zip(&b.edits).all(|(a, b)| same_edit(a, b))
            })
    }
}

/// One thing a plan does: a change to one Item in one Harness, written to one
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub harness: Harness,
    pub change: Change,
    /// The file the change is written to.
    pub file: ShownPath,
    /// Who the setting reaches, for a Project setting. `None` at Global
    /// scope: the user's own settings for that Harness.
    pub sharing: Option<Sharing>,
    /// The Project the change is for; `None` for a change everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ShownPath>,
    /// What kind of Item it changes. A Skill unless said otherwise (and then
    /// left out), so Activity written before Plugins existed still reads.
    #[serde(default, skip_serializing_if = "is_skill")]
    pub kind: ItemKind,
}

fn is_skill(kind: &ItemKind) -> bool {
    *kind == ItemKind::Skill
}

/// What a step does to an Item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    /// Turn on the Item named `item`.
    TurnOn { item: String },
    /// Turn off the Item named `item`.
    TurnOff { item: String },
    /// Drop a Project's own setting for the Item named `item`, so it follows
    /// the Everywhere setting there again ("Use Everywhere setting").
    UseEverywhere { item: String },
    /// Put a Project's own setting for the Item named `item` back (undoing
    /// [`Change::UseEverywhere`]).
    SetForProject { item: String },
}

impl Change {
    /// The change that reverses this one.
    pub fn reversed(&self) -> Change {
        match self {
            Change::TurnOn { item } => Change::TurnOff { item: item.clone() },
            Change::TurnOff { item } => Change::TurnOn { item: item.clone() },
            Change::UseEverywhere { item } => Change::SetForProject { item: item.clone() },
            Change::SetForProject { item } => Change::UseEverywhere { item: item.clone() },
        }
    }

    /// The name of the Item it changes.
    pub fn item(&self) -> &str {
        match self {
            Change::TurnOn { item }
            | Change::TurnOff { item }
            | Change::UseEverywhere { item }
            | Change::SetForProject { item } => item,
        }
    }
}

/// Who a Project setting reaches (see the glossary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sharing {
    JustMe,
    SharedViaGit,
}

/// One file a plan writes, with its text before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileWrite {
    pub file: ShownPath,
    pub format: Format,
    /// The text read when planning; `None` when the file didn't exist. Apply
    /// refuses to write if the file no longer has exactly this text.
    pub before: Option<String>,
    /// The text it will have; `None` to remove it (only Undo of a change that
    /// created the file does that).
    pub after: Option<String>,
    /// The keys this write changes, kept in Activity so the change can be
    /// undone on its own later.
    pub edits: Vec<KeyEdit>,
}
