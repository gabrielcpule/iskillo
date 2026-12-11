//! Commands for Check my setup and the first-launch walkthrough. Thin
//! wrappers over `iskillo-core`, like [`crate::commands`]; the UI side is in
//! `app/ui/src/bridge/core.ts`.

use crate::commands::{AppState, TurnFailure};
use iskillo_core::ShownEntry;
use iskillo_core::{ActivityEntry, Iskillo, Plan, SetupCheck, SetupProgress, WriteError};
use tauri::State;
use tauri::ipc::Channel;

/// Check my setup (see `Iskillo::check_my_setup`): every Finding over what's
/// installed. Reads only; off the main thread, since it reads every
/// installed Item's files. How far it has got goes to `on_progress` as it
/// runs (`SetupProgress`: counts and the name of what it's reading, as the
/// lists show it), so the UI can show it's working (#98).
#[tauri::command]
pub async fn check_setup(
    on_progress: Channel<SetupProgress>,
    state: State<'_, AppState>,
) -> Result<SetupCheck, String> {
    let iskillo = state.iskillo().ok_or_else(core_not_open)?;
    tauri::async_runtime::spawn_blocking(move || {
        // A window that went away just stops hearing about it.
        iskillo.check_my_setup_with(&mut |progress| {
            let _ = on_progress.send(progress.clone());
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// Applies the fix for Finding `finding_id`, as it is now, through the
/// safe-write pipeline (planning again only when that's obviously safe, as
/// for a switch). Returns the Activity entry, for the toast's Undo.
#[tauri::command]
pub async fn fix_setup_finding(
    finding_id: String,
    state: State<'_, AppState>,
) -> Result<ShownEntry, TurnFailure> {
    let iskillo = state.iskillo().ok_or_else(|| TurnFailure::Other {
        message: core_not_open(),
    })?;
    tauri::async_runtime::spawn_blocking(move || fix_in(&iskillo, &finding_id))
        .await
        .map_err(|e| TurnFailure::Other {
            message: e.to_string(),
        })?
        .map(ShownEntry::from)
}

pub fn fix_in(iskillo: &Iskillo, finding_id: &str) -> Result<ActivityEntry, TurnFailure> {
    let plan_it = |iskillo: &Iskillo| iskillo.plan_setup_fix(finding_id);
    let plan = plan_it(iskillo).map_err(|e| TurnFailure::Other {
        message: e.to_string(),
    })?;
    iskillo
        .apply_replanning(&plan, plan_it)
        .map_err(|error| failure_of_plan(&plan, error))
}

/// Why `plan` wasn't applied. A parser's message can quote a settings file,
/// which can hold keys, so it's left out.
fn failure_of_plan(plan: &Plan, error: WriteError) -> TurnFailure {
    match error {
        error @ WriteError::ChangedSincePlanned { .. } => TurnFailure::of(plan, error),
        error => failure_of(error),
    }
}

fn failure_of(error: WriteError) -> TurnFailure {
    let message = match error {
        WriteError::Invalid { file, .. } => {
            format!("the new {file} wouldn't be valid, so nothing was written")
        }
        WriteError::ActivityUnreadable { file, .. } => {
            format!("couldn't read the Activity log {file}, so nothing was written")
        }
        other => other.to_string(),
    };
    TurnFailure::Other { message }
}

/// Whether this is the first launch, so the walkthrough opens. False when
/// the core didn't open: then there's nothing to walk through.
#[tauri::command]
pub fn first_launch(state: State<'_, AppState>) -> bool {
    state
        .iskillo()
        .is_some_and(|iskillo| iskillo.first_launch())
}

/// Remembers that the walkthrough was closed, in iskillo's data folder.
#[tauri::command]
pub fn close_walkthrough(state: State<'_, AppState>) -> Result<(), String> {
    let iskillo = state.iskillo().ok_or_else(core_not_open)?;
    iskillo.close_walkthrough().map_err(|e| e.to_string())
}

fn core_not_open() -> String {
    "iskillo couldn't read this computer's settings".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::Environment;
    use iskillo_testkit::FakeHome;
    use serde_json::json;

    #[test]
    fn the_check_and_its_fix_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        home.write(".claude/skills/synced/notes.txt", "left over\n");
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let sent = serde_json::to_value(iskillo.check_my_setup()).expect("serializes");

        let findings = sent["findings"].as_array().expect("findings");
        let leftover = findings
            .iter()
            .find(|f| f["kind"]["kind"] == "leftoverFolder")
            .expect("a leftover folder");
        assert_eq!(leftover["severity"], "minor");
        assert_eq!(leftover["kind"]["place"], json!({ "harness": "claude" }));
        assert_eq!(
            leftover["harnesses"],
            json!(["claude", "opencode"]),
            "{leftover}"
        );
        let mismatch = findings
            .iter()
            .find(|f| f["kind"]["kind"] == "mismatch")
            .expect("a mismatch");
        assert_eq!(
            mismatch["kind"],
            json!({ "kind": "mismatch", "offIn": ["claude"], "onIn": ["opencode"], "skills": ["chart-maker"] })
        );
        assert_eq!(mismatch["fix"]["label"], "Turn it off in OpenCode too");
        assert_eq!(mismatch["fix"]["turnOff"][0]["skills"], 1);
        let twice = findings
            .iter()
            .find(|f| f["kind"]["kind"] == "seenTwice")
            .expect("seen twice");
        assert_eq!(twice["kind"]["harness"], "opencode");
        assert_eq!(twice["kind"]["extraLinks"], json!([]));
        assert_eq!(twice["kind"]["linkedIn"], json!(["meeting-notes"]));
        assert_eq!(twice["kind"]["otherNames"], json!([]));
        assert_eq!(twice["kind"]["readsClaudeFolder"], json!(true));
        assert_eq!(
            twice["kind"]["ownFolder"]["shown"],
            ["~", ".config", "opencode", "skills"].join(std::path::MAIN_SEPARATOR_STR)
        );
        assert_eq!(twice["fix"]["label"], "Fix duplicates");
        assert_eq!(twice["fix"]["turnOff"], json!([]));

        let id = mismatch["id"].as_str().unwrap();
        let entry = fix_in(&iskillo, id).expect("fixes");
        let entry = serde_json::to_value(&entry).unwrap();
        assert_eq!(
            entry["steps"][0]["change"],
            json!({ "kind": "turnOff", "item": "chart-maker" })
        );
        assert_eq!(entry["steps"][0]["harness"], "opencode");
        assert_eq!(
            serde_json::to_value(fix_in(&iskillo, id).expect_err("already fixed")).unwrap(),
            json!({ "kind": "other", "message": "your setup changed since this was found, so nothing was written; check again" })
        );
    }

    #[test]
    fn progress_reaches_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let mut sent = Vec::new();

        iskillo.check_my_setup_with(&mut |progress| {
            sent.push(serde_json::to_value(progress).expect("serializes"));
        });

        let total = sent[0]["total"].as_u64().expect("a total");
        assert_eq!(sent[0]["checked"], 0);
        assert!(sent[0]["reading"].is_string(), "{}", sent[0]);
        assert_eq!(
            sent.last(),
            Some(&json!({ "checked": total, "total": total, "reading": null }))
        );
        let home_path = home.path().to_string_lossy().into_owned();
        for progress in &sent {
            let text = progress.to_string();
            assert!(!text.contains(&home_path), "no paths: {text}");
            assert!(!text.contains("fixture-secret"), "no secrets: {text}");
        }
    }

    #[test]
    fn a_fix_that_fails_never_quotes_a_settings_file() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let check = serde_json::to_value(iskillo.check_my_setup()).expect("serializes");
        let mismatch = check["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .find(|f| f["kind"]["kind"] == "mismatch")
            .expect("a mismatch");
        home.write(
            ".config/opencode/opencode.jsonc",
            "{ \"mcp\": { \"key\": \"sk-secret-value }",
        );

        let failure = fix_in(&iskillo, mismatch["id"].as_str().unwrap()).expect_err("refused");
        let invalid = failure_of(WriteError::Invalid {
            file: "~/.codex/config.toml".to_owned(),
            reason: "KEY = \"sk-secret-value".to_owned(),
        });

        for failure in [failure, invalid] {
            let sent = serde_json::to_string(&failure).expect("serializes");
            assert!(!sent.contains("sk-secret"), "{sent}");
        }
    }

    #[test]
    fn neither_the_check_nor_a_fix_the_ui_is_sent_quotes_a_broken_settings_file() {
        use crate::broken_settings::{assert_clean, home};
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let check = iskillo.check_my_setup();
        assert_clean("check_setup", &check);
        for finding in &check.findings {
            assert_clean("fix_setup_finding", &fix_in(&iskillo, &finding.id));
        }
    }
}
