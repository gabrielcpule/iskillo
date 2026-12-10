//! Tauri commands for the Plugins tab: each a thin wrapper over the core's
//! `Iskillo::plugins` and `plan_turn_plugin(_as)`. The UI side lives in
//! `app/ui/src/bridge/core.ts` (`listPlugins`, `setPluginState`).

use crate::commands::{AppState, TurnFailure};
use iskillo_core::ShownEntry;
use iskillo_core::plugins::{PluginTurnError, Plugins};
use iskillo_core::{ActivityEntry, Harness, Iskillo, Scope, Sharing};
use std::path::PathBuf;
use tauri::State;

fn scope_of(folder: Option<&str>) -> Scope {
    match folder {
        None => Scope::Global,
        Some(folder) => Scope::Project(PathBuf::from(folder)),
    }
}

/// Each AI tool's Plugins everywhere, or in the Project in `project`. Reads
/// only; off the main thread, since it reads every Plugin's folder.
#[tauri::command]
pub async fn list_plugins(
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<Plugins, String> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| "iskillo couldn't open your home folder".to_owned())?;
    tauri::async_runtime::spawn_blocking(move || plugins_in(&iskillo, project.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

fn plugins_in(iskillo: &Iskillo, project: Option<&str>) -> Plugins {
    iskillo.plugins(scope_of(project))
}

/// Turns one Plugin (by its id) on or off for one AI tool everywhere, or in
/// the Project in `project` (saved as `sharing`, or the AI tool's default
/// there), with that tool's own switch. Plans again after an outside edit
/// only when that's obviously safe. Returns the Activity entry, for the
/// toast's Undo.
#[tauri::command]
pub async fn set_plugin_state(
    plugin_id: String,
    harness: Harness,
    on: bool,
    project: Option<String>,
    sharing: Option<Sharing>,
    state: State<'_, AppState>,
) -> Result<ShownEntry, TurnFailure> {
    let iskillo = state.iskillo().ok_or_else(|| TurnFailure::Other {
        message: "iskillo couldn't open your home folder".to_owned(),
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        turn_in(
            &iskillo,
            &plugin_id,
            harness,
            on,
            project.as_deref(),
            sharing,
        )
    })
    .await
    .map_err(|e| TurnFailure::Other {
        message: e.to_string(),
    })?
    .map(ShownEntry::from)
}

fn turn_in(
    iskillo: &Iskillo,
    plugin_id: &str,
    harness: Harness,
    on: bool,
    project: Option<&str>,
    sharing: Option<Sharing>,
) -> Result<ActivityEntry, TurnFailure> {
    let plan_it = |iskillo: &Iskillo| {
        let scope = scope_of(project);
        match sharing {
            Some(sharing) => iskillo.plan_turn_plugin_as(plugin_id, harness, scope, on, sharing),
            None => iskillo.plan_turn_plugin(plugin_id, harness, scope, on),
        }
    };
    let plan = plan_it(iskillo).map_err(|error| match error {
        PluginTurnError::SharedThroughGit { file } => TurnFailure::SharedThroughGit { file },
        PluginTurnError::SharedNotChosen { harness, file } => {
            TurnFailure::ChooseShared { harness, file }
        }
        other => TurnFailure::Other {
            message: other.to_string(),
        },
    })?;
    iskillo
        .apply_replanning(&plan, plan_it)
        .map_err(|error| TurnFailure::of(&plan, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::Environment;
    use iskillo_testkit::FakeHome;
    use serde_json::json;

    #[test]
    fn plugins_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let sent = serde_json::to_value(plugins_in(&iskillo, None)).expect("serializes");

        assert_eq!(sent["scope"], "global");
        assert_eq!(sent["harnesses"], json!(["claude", "codex", "opencode"]));
        let group = &sent["groups"][0];
        assert_eq!(group["id"], "claude:acme-tools");
        assert_eq!(group["harness"], "claude");
        assert_eq!(group["repository"], "acme-labs/acme-tools");
        assert_eq!(
            group["counts"][0],
            json!({ "harness": "claude", "on": 2, "of": 3, "managedElsewhere": 0 })
        );
        let helper = &group["plugins"][0];
        assert_eq!(helper["id"], "claude:commit-helper@acme-tools");
        assert_eq!(helper["key"], "commit-helper@acme-tools");
        assert_eq!(helper["name"], "commit-helper");
        assert_eq!(helper["version"], "1.2.0");
        assert_eq!(
            helper["contents"],
            json!({ "skills": 1, "mcpServers": 0, "commands": 2, "agents": 1, "hooks": 1 })
        );
        assert_eq!(helper["hookEvents"], json!(["PreToolUse"]));
        assert_eq!(helper["runsCode"], true);
        assert_eq!(helper["state"], "on");
        assert_eq!(helper["stateUnknown"], false);
        assert_eq!(helper["installed"], json!({ "kind": "user" }));
        assert_eq!(helper["noSwitch"], json!(null));
        assert!(helper.get("project").is_none());
        let remote = sent["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["plugins"].as_array().unwrap())
            .find(|p| p["key"] == "visualize@openai-curated-remote")
            .expect("the remote plugin");
        assert_eq!(remote["noSwitch"], "codexRemotePlugin");
    }

    #[test]
    fn a_just_me_plugin_change_to_a_tracked_settings_file_reaches_the_ui_as_shared_through_git() {
        let home = FakeHome::machine();
        let dir = home.join("code/team-app");
        home.write("code/team-app/.claude/settings.local.json", "{}\n");
        for args in [&["init", "-q"][..], &["add", "-f", "."]] {
            let status = home.git(&dir, args).status().expect("git runs");
            assert!(status.success(), "git {args:?}");
        }
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let project = dir.display().to_string();
        let turn_off = |sharing| {
            turn_in(
                &iskillo,
                "claude:commit-helper@acme-tools",
                Harness::ClaudeCode,
                false,
                Some(&project),
                sharing,
            )
        };

        let refused = serde_json::to_value(turn_off(None).expect_err("refused")).unwrap();

        assert_eq!(refused["kind"], "shared-through-git");
        let file = refused["file"].as_str().unwrap();
        assert!(file.ends_with("settings.local.json"), "{file}");
        // The UI's button asks again, Shared via git.
        let entry = turn_off(Some(Sharing::SharedViaGit)).expect("saves shared via git");
        assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    }

    #[test]
    fn a_plugin_switch_and_its_undo_reach_the_ui_with_the_plugin_kind() {
        let home = FakeHome::machine();
        let original = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let entry = turn_in(
            &iskillo,
            "claude:commit-helper@acme-tools",
            Harness::ClaudeCode,
            false,
            None,
            None,
        )
        .expect("turns off");
        let sent = serde_json::to_value(ShownEntry::from(entry.clone())).expect("serializes");

        assert_eq!(sent["steps"][0]["kind"], "plugin");
        assert_eq!(
            sent["steps"][0]["change"],
            json!({ "kind": "turnOff", "item": "commit-helper" })
        );
        assert_eq!(
            sent["files"][0].get("edits"),
            None,
            "values stay in the core"
        );
        assert_eq!(
            entry.files[0].edits[0].path,
            ["enabledPlugins", "commit-helper@acme-tools"]
        );
        iskillo.undo(entry.id).expect("undoes");
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            original
        );
    }

    #[test]
    fn no_plugin_list_or_switch_the_ui_is_sent_quotes_a_broken_settings_file() {
        use crate::broken_settings::{assert_clean, home, projects};
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        for project in projects(&home) {
            let project = project.as_deref();
            let plugins = plugins_in(&iskillo, project);
            assert_clean("list_plugins", &plugins);
            for plugin in plugins.all() {
                for sharing in [None, Some(Sharing::JustMe), Some(Sharing::SharedViaGit)] {
                    for on in [true, false] {
                        let turned =
                            turn_in(&iskillo, &plugin.id, plugin.harness, on, project, sharing);
                        assert_clean("set_plugin_state", &turned);
                    }
                }
            }
        }
    }
}
