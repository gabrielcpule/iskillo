//! Make available in Codex (#37): the app's side of
//! `Iskillo::plan_make_available` and `Iskillo::make_available`, for the
//! action on a "Doesn't work in Codex" cell (one Skill on its page, or a
//! whole group in My setup). The change starts off in Codex and is undone
//! from its toast or Activity, so it's made at once, planned and applied
//! under the data folder's lock as one change.

use crate::commands::{AppState, TurnFailure};
use iskillo_core::{
    Harness, Iskillo, MakeAvailableError, MakeAvailableSkip, ShownEntry, WriteError,
};
use serde::Serialize;
use tauri::State;

/// A change made: its Activity entry (for the toast's Undo), and the Skills
/// asked for that it left alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeAvailable {
    /// As the webview gets it: without the keys' values (#79).
    pub entry: ShownEntry,
    pub skipped: Vec<MakeAvailableSkip>,
}

/// Makes the Skills `item_ids` available in Codex, kept off there. Skills
/// that can't be are left alone and listed; refused when none can.
pub fn make_available_in_codex(
    iskillo: &Iskillo,
    item_ids: &[String],
) -> Result<MadeAvailable, TurnFailure> {
    let planned = iskillo.plan_make_available(item_ids).map_err(failure)?;
    let entry = iskillo.make_available(&planned).map_err(failure)?;
    Ok(MadeAvailable {
        entry: entry.into(),
        skipped: planned.skipped,
    })
}

fn failure(error: MakeAvailableError) -> TurnFailure {
    match error {
        MakeAvailableError::ChangedSincePlanned { file }
        | MakeAvailableError::Write(WriteError::ChangedSincePlanned { file }) => {
            TurnFailure::ChangedOutside {
                harness: Some(Harness::Codex),
                file,
            }
        }
        MakeAvailableError::SetupChangedSincePlanned => TurnFailure::ChangedSinceShown,
        other => TurnFailure::Other {
            message: other.to_string(),
        },
    }
}

/// The command: off the UI thread, since it reads the whole setup.
#[tauri::command]
pub async fn make_available(
    item_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<MadeAvailable, TurnFailure> {
    let iskillo = state.iskillo().ok_or_else(|| TurnFailure::Other {
        message: "iskillo's core couldn't open".to_owned(),
    })?;
    tauri::async_runtime::spawn_blocking(move || make_available_in_codex(&iskillo, &item_ids))
        .await
        .map_err(|e| TurnFailure::Other {
            message: e.to_string(),
        })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::Environment;
    use iskillo_testkit::FakeHome;

    #[test]
    fn a_group_is_made_available_as_one_change() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();
        let ids = ["orchestra/chart-maker", "orchestra/csv-wrangler"].map(str::to_owned);

        let made = make_available_in_codex(&iskillo, &ids).expect("makes them available");

        assert!(made.skipped.is_empty());
        assert_eq!(iskillo.activity().unwrap().len(), 1);
        let json = serde_json::to_value(&made).unwrap();
        assert_eq!(json["entry"]["id"], made.entry.id);
    }

    #[test]
    fn a_skill_codex_sees_already_is_refused_in_the_cores_words() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();

        let refused = make_available_in_codex(&iskillo, &["release-notes".to_owned()]);

        let json = serde_json::to_value(refused.unwrap_err()).unwrap();
        assert_eq!(json["kind"], "other");
        assert!(
            json["message"]
                .as_str()
                .unwrap()
                .contains("Codex already sees")
        );
    }

    #[test]
    fn a_setup_that_changed_since_it_was_shown_is_said_so() {
        assert_eq!(
            failure(MakeAvailableError::SetupChangedSincePlanned),
            TurnFailure::ChangedSinceShown
        );
    }
}
