//! Clear history (#45): the app's side of `Iskillo::plan_clear_history` and
//! `Iskillo::clear_history`, for Settings. The preview the confirmation
//! shows is what's cleared: `clear_history` gets it back, works it out again
//! under the data folder's lock and clears only if it's the same.

use crate::commands::AppState;
use iskillo_core::{ClearHistory, ClearHistoryError, ClearedHistory, Iskillo};
use serde::Serialize;
use tauri::State;

/// Why Clear history wasn't previewed or done; nothing was removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum HistoryFailure {
    /// Activity changed since the preview (a change was made or finished):
    /// look again.
    ChangedSinceShown,
    /// A refusal partway, and the folders already set aside couldn't all be
    /// moved back: those (`not_put_back`, in iskillo's data folder) hold the
    /// backups of changes that can no longer be undone; the next Clear
    /// history removes them. `message` is the core's words.
    #[serde(rename_all = "camelCase")]
    Stopped {
        not_put_back: Vec<String>,
        message: String,
    },
    /// Anything else, in the core's words.
    Other { message: String },
}

impl HistoryFailure {
    fn other(error: impl ToString) -> HistoryFailure {
        HistoryFailure::Other {
            message: error.to_string(),
        }
    }
}

impl From<ClearHistoryError> for HistoryFailure {
    fn from(error: ClearHistoryError) -> HistoryFailure {
        match error {
            ClearHistoryError::ChangedSinceShown => HistoryFailure::ChangedSinceShown,
            stopped @ ClearHistoryError::Stopped { .. } => {
                let message = stopped.to_string();
                let ClearHistoryError::Stopped { not_put_back, .. } = stopped else {
                    unreachable!()
                };
                HistoryFailure::Stopped {
                    not_put_back,
                    message,
                }
            }
            other => HistoryFailure::other(other),
        }
    }
}

/// The preview: how many changes, roughly how much, and which stay.
pub fn preview(iskillo: &Iskillo) -> Result<ClearHistory, HistoryFailure> {
    iskillo.plan_clear_history().map_err(HistoryFailure::other)
}

/// Clears exactly what `shown` (the preview) says.
pub fn clear(iskillo: &Iskillo, shown: &ClearHistory) -> Result<ClearedHistory, HistoryFailure> {
    Ok(iskillo.clear_history(shown)?)
}

fn core(state: &State<'_, AppState>) -> Result<std::sync::Arc<Iskillo>, HistoryFailure> {
    state
        .iskillo()
        .ok_or_else(|| HistoryFailure::other("iskillo's core couldn't open"))
}

/// The confirmation's preview. Reads only; off the UI thread, as it sizes
/// every backup.
#[tauri::command]
pub async fn plan_clear_history(
    state: State<'_, AppState>,
) -> Result<ClearHistory, HistoryFailure> {
    let iskillo = core(&state)?;
    tauri::async_runtime::spawn_blocking(move || preview(&iskillo))
        .await
        .map_err(HistoryFailure::other)?
}

/// Clears the history the confirmation showed (`shown`); refused as
/// `changed-since-shown` if Activity changed since.
#[tauri::command]
pub async fn clear_history(
    shown: ClearHistory,
    state: State<'_, AppState>,
) -> Result<ClearedHistory, HistoryFailure> {
    let iskillo = core(&state)?;
    tauri::async_runtime::spawn_blocking(move || clear(&iskillo, &shown))
        .await
        .map_err(HistoryFailure::other)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::{Environment, Harness, Scope};
    use iskillo_testkit::FakeHome;

    fn turned_off(home: &FakeHome) -> Iskillo {
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();
        let plan = iskillo
            .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
            .unwrap();
        iskillo.apply(&plan).unwrap();
        iskillo
    }

    #[test]
    fn the_preview_and_what_was_cleared_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let iskillo = turned_off(&home);

        let shown = preview(&iskillo).expect("previews");
        let json = serde_json::to_value(&shown).unwrap();
        assert_eq!(json["entries"], serde_json::json!([1]));
        assert!(json["bytes"].as_u64().unwrap() > 0);
        assert_eq!(json["left"], serde_json::json!([]));

        // The preview comes back from the UI as it went.
        let back: ClearHistory = serde_json::from_value(json).unwrap();
        let cleared = clear(&iskillo, &back).expect("clears");
        let json = serde_json::to_value(&cleared).unwrap();
        assert_eq!(json["entries"], serde_json::json!([1]));
        assert_eq!(json["notRemoved"], serde_json::json!([]));
        let entry = serde_json::to_value(&iskillo.activity().unwrap()[0]).unwrap();
        assert!(entry["historyClearedAt"].is_string(), "{entry}");
    }

    #[test]
    fn a_clear_that_couldnt_move_everything_back_names_the_folders() {
        let failure = HistoryFailure::from(ClearHistoryError::Stopped {
            reason: "refused".to_owned(),
            entries: vec![1],
            not_put_back: vec!["backups/.clearing-1-0".to_owned()],
        });

        let json = serde_json::to_value(&failure).unwrap();

        assert_eq!(json["kind"], "stopped");
        assert_eq!(
            json["notPutBack"],
            serde_json::json!(["backups/.clearing-1-0"])
        );
        assert!(
            json["message"]
                .as_str()
                .unwrap()
                .contains("can no longer be undone")
        );
    }

    #[test]
    fn a_history_that_changed_since_it_was_shown_is_said_so() {
        let home = FakeHome::machine();
        let iskillo = turned_off(&home);
        let shown = preview(&iskillo).unwrap();
        let plan = iskillo
            .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, true)
            .unwrap();
        iskillo.apply(&plan).unwrap();

        let refused = clear(&iskillo, &shown).unwrap_err();

        assert_eq!(refused, HistoryFailure::ChangedSinceShown);
        assert_eq!(
            serde_json::to_value(&refused).unwrap()["kind"],
            "changed-since-shown"
        );
    }
}
