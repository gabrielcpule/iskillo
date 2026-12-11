//! Pin a copy (#26): the app's side of `Iskillo::plan_pin` and
//! `Iskillo::plan_unpin` (and of `plan_forget_pin` and
//! `plan_remove_pinned_copy`, #82), under "Advanced" on an Item's page. Each
//! plans and applies at once (one Activity entry, one Undo); the page already
//! showed whether it's possible and why not, and the plan's notes, from
//! `ItemDetail.pins`.

use crate::commands::AppState;
use iskillo_core::ShownEntry;
use iskillo_core::{ActivityEntry, Harness, Iskillo, PinError, WriteError};
use serde::Serialize;
use tauri::State;

/// Why a Pin or Unpin wasn't made. Nothing was changed in any case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PinFailure {
    /// The core refused it, with why (the same reasons the page shows).
    Refused { reason: PinError },
    /// A file, link or folder changed outside iskillo since the page was
    /// read: look again and retry.
    ChangedOutside { file: String },
    /// The Library's folder of the Skill (`folder`, shown) changed after the
    /// Pin was planned (`npx skills update` ran meanwhile, say), so nothing
    /// was copied: look again and retry.
    LibraryChanged { folder: String },
    /// Anything else, in the core's words.
    Other { message: String },
}

impl From<PinError> for PinFailure {
    fn from(reason: PinError) -> PinFailure {
        PinFailure::Refused { reason }
    }
}

impl From<WriteError> for PinFailure {
    fn from(error: WriteError) -> PinFailure {
        match error {
            WriteError::ChangedSincePlanned { file } | WriteError::ChangedSince { file } => {
                PinFailure::ChangedOutside { file }
            }
            WriteError::FolderChangedSincePlanned { folder } => {
                PinFailure::LibraryChanged { folder }
            }
            other => PinFailure::other(other),
        }
    }
}

impl PinFailure {
    fn other(error: impl ToString) -> PinFailure {
        PinFailure::Other {
            message: error.to_string(),
        }
    }
}

/// Pins (or with `pin` false, unpins) the Skill `item_id` in `harness`.
/// Returns the Activity entry, for the toast's Undo.
pub fn pin_in(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
    pin: bool,
) -> Result<ActivityEntry, PinFailure> {
    let plan = if pin {
        iskillo.plan_pin(item_id, harness)?
    } else {
        iskillo.plan_unpin(item_id, harness)?
    };
    Ok(iskillo.apply(&plan)?)
}

/// Forgets the Pin of `item_id` in `harness` whose copy is gone (npx skills
/// replaced it): only its record goes. Returns the Activity entry.
pub fn forget_in(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
) -> Result<ActivityEntry, PinFailure> {
    let plan = iskillo.plan_forget_pin(item_id, harness)?;
    Ok(iskillo.apply(&plan)?)
}

/// Removes the pinned copy of `item_id` in `harness` whose Library folder is
/// gone (the Skill was uninstalled): the copy is kept in iskillo's data
/// folder for the Undo. Returns the Activity entry.
pub fn remove_in(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
) -> Result<ActivityEntry, PinFailure> {
    let plan = iskillo.plan_remove_pinned_copy(item_id, harness)?;
    Ok(iskillo.apply(&plan)?)
}

/// Removes a pinned copy left after its Skill was uninstalled, for its
/// page's "Remove the copy".
#[tauri::command]
pub async fn remove_pinned_copy(
    item_id: String,
    harness: Harness,
    state: State<'_, AppState>,
) -> Result<ShownEntry, PinFailure> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| PinFailure::other("iskillo couldn't open your home folder"))?;
    tauri::async_runtime::spawn_blocking(move || remove_in(&iskillo, &item_id, harness))
        .await
        .map_err(PinFailure::other)?
        .map(ShownEntry::from)
}

/// Forgets a Pin whose copy is gone, for its page's "Forget this pin".
#[tauri::command]
pub async fn forget_pin(
    item_id: String,
    harness: Harness,
    state: State<'_, AppState>,
) -> Result<ShownEntry, PinFailure> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| PinFailure::other("iskillo couldn't open your home folder"))?;
    tauri::async_runtime::spawn_blocking(move || forget_in(&iskillo, &item_id, harness))
        .await
        .map_err(PinFailure::other)?
        .map(ShownEntry::from)
}

/// Pins a copy of the Library Skill `item_id` in `harness`: library updates
/// stop reaching it there.
#[tauri::command]
pub async fn pin_skill(
    item_id: String,
    harness: Harness,
    state: State<'_, AppState>,
) -> Result<ShownEntry, PinFailure> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| PinFailure::other("iskillo couldn't open your home folder"))?;
    tauri::async_runtime::spawn_blocking(move || pin_in(&iskillo, &item_id, harness, true))
        .await
        .map_err(PinFailure::other)?
        .map(ShownEntry::from)
}

/// Unpins the Skill `item_id` (the Library Skill or its pinned copy) in
/// `harness`: the copy is kept in iskillo's data folder and the library's
/// copy reaches that AI tool again.
#[tauri::command]
pub async fn unpin_skill(
    item_id: String,
    harness: Harness,
    state: State<'_, AppState>,
) -> Result<ShownEntry, PinFailure> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| PinFailure::other("iskillo couldn't open your home folder"))?;
    tauri::async_runtime::spawn_blocking(move || pin_in(&iskillo, &item_id, harness, false))
        .await
        .map_err(PinFailure::other)?
        .map(ShownEntry::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::Environment;
    use iskillo_testkit::FakeHome;

    #[test]
    fn a_refusal_reaches_the_ui_with_its_reason() {
        let failure = PinFailure::from(PinError::OpenCodeKeysByName {
            item: "release-notes".to_owned(),
        });

        let json = serde_json::to_value(&failure).unwrap();

        assert_eq!(json["kind"], "refused");
        assert_eq!(json["reason"]["kind"], "openCodeKeysByName");
    }

    #[test]
    fn pin_then_unpin_each_make_one_activity_entry() {
        let home = FakeHome::builder().claude_code().codex().library().build();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let pinned = pin_in(&iskillo, "release-notes", Harness::ClaudeCode, true).expect("pins");
        let unpinned =
            pin_in(&iskillo, "release-notes", Harness::ClaudeCode, false).expect("unpins");

        assert_eq!((pinned.id, unpinned.id), (1, 2));
        assert!(iskillo_testkit::is_link(
            &home.join(".claude/skills/release-notes")
        ));
    }

    #[test]
    fn a_library_that_changed_after_the_pin_was_planned_is_its_own_failure() {
        let failure = PinFailure::from(WriteError::FolderChangedSincePlanned {
            folder: "~/.agents/skills/release-notes".to_owned(),
        });

        let json = serde_json::to_value(&failure).unwrap();

        assert_eq!(json["kind"], "library-changed");
        assert_eq!(json["folder"], "~/.agents/skills/release-notes");
    }

    #[test]
    fn a_copy_left_after_uninstall_is_removed_in_one_activity_entry() {
        let home = FakeHome::builder().claude_code().codex().library().build();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        pin_in(&iskillo, "release-notes", Harness::ClaudeCode, true).expect("pins");
        let plan = iskillo
            .plan_uninstall("npx-skills:acme-labs/agent-skills/release-notes")
            .expect("plans");
        iskillo.uninstall(&plan).expect("uninstalls");

        let removed =
            remove_in(&iskillo, "folder/release-notes", Harness::ClaudeCode).expect("removes");

        assert_eq!(removed.id, 3);
        assert!(!home.join(".claude/skills/release-notes").exists());
    }
}
