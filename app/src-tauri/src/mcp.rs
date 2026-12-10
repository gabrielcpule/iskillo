//! The MCP servers tab's command: turning an MCP Server on or off. The
//! servers themselves reach the UI with the inventory (`list_inventory`,
//! its `mcpServers`). A thin wrapper over the core, like [`crate::commands`];
//! the UI side lives in `app/ui/src/bridge/core.ts`.

use crate::commands::{AppState, TurnFailure};
use iskillo_core::ShownEntry;
use iskillo_core::mcp::McpTurnError;
use iskillo_core::{ActivityEntry, Harness, Iskillo, Scope, Sharing};
use std::path::PathBuf;
use tauri::State;

/// Turns one MCP Server (by inventory id) on or off for one AI tool
/// everywhere, or in the Project in `project` (saved as `sharing`, or the
/// AI tool's default there: Just me where it can), with that AI tool's own
/// off switch. Plans, then applies exactly that plan through the core's
/// safe-write pipeline, planning again only when an outside edit makes that
/// obviously safe. Returns the Activity entry, for the toast's Undo.
#[tauri::command]
pub async fn set_mcp_state(
    item_id: String,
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
        turn_in(&iskillo, &item_id, harness, on, project.as_deref(), sharing)
    })
    .await
    .map_err(|e| TurnFailure::Other {
        message: e.to_string(),
    })?
    .map(ShownEntry::from)
}

fn turn_in(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
    on: bool,
    project: Option<&str>,
    sharing: Option<Sharing>,
) -> Result<ActivityEntry, TurnFailure> {
    let plan_it = |iskillo: &Iskillo| {
        let scope = match project {
            None => Scope::Global,
            Some(folder) => Scope::Project(PathBuf::from(folder)),
        };
        match sharing {
            Some(sharing) => iskillo.plan_mcp_turn_as(item_id, harness, scope, on, sharing),
            None => iskillo.plan_mcp_turn(item_id, harness, scope, on),
        }
    };
    let plan = plan_it(iskillo).map_err(|error| match error {
        McpTurnError::SharedThroughGit { file } => TurnFailure::SharedThroughGit { file },
        McpTurnError::SharedNotChosen { harness, file } => {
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
    use iskillo_testkit::{FakeHome, names};
    use serde_json::json;

    fn open(home: &FakeHome) -> Iskillo {
        Iskillo::new(Environment::stand_in(home.path())).expect("opens")
    }

    #[test]
    fn mcp_servers_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::builder().codex().build();
        let sent = serde_json::to_value(open(&home).inventory(Scope::Global)).unwrap();

        let sep = std::path::MAIN_SEPARATOR;
        let config = json!({
            "path": home.join(".codex/config.toml"),
            "shown": format!("~{sep}.codex{sep}config.toml"),
        });
        let lint_pack = |rest: &str| {
            let rel = format!(".codex/plugins/cache/acme-tools/lint-pack/1.4.0{rest}");
            json!({
                "path": home.join(&rel),
                "shown": format!("~/{rel}").replace('/', std::path::MAIN_SEPARATOR_STR),
            })
        };
        assert_eq!(
            sent["mcpServers"],
            json!([{
                "id": "settings",
                "source": { "kind": "settings" },
                "place": null,
                "items": [
                    {
                        "id": "settings/docs-search",
                        "kind": "mcpServer",
                        "name": "docs-search",
                        "harnesses": [{
                            "harness": "codex",
                            "state": "off",
                            "transport": {
                                "kind": "url",
                                "url": "https://mcp.docs-search.example/mcp",
                                "protocol": "http",
                                "headers": [],
                                "tokenFrom": "DOCS_SEARCH_TOKEN",
                            },
                            "needsSetup": ["DOCS_SEARCH_TOKEN"],
                            "definedIn": config,
                            "managedBy": null,
                            "notPossible": null,
                        }],
                    },
                    {
                        "id": "settings/weather",
                        "kind": "mcpServer",
                        "name": "weather",
                        "harnesses": [{
                            "harness": "codex",
                            "state": "on",
                            "transport": {
                                "kind": "command",
                                "command": "npx",
                                "args": ["-y", "weather-mcp@1.4.2"],
                                "env": ["WEATHER_API_KEY"],
                            },
                            "definedIn": config,
                            "managedBy": null,
                            "notPossible": null,
                        }],
                    },
                ],
                "counts": [
                    { "harness": "claude", "on": 0, "of": 0, "managedElsewhere": 0 },
                    { "harness": "codex", "on": 1, "of": 2, "managedElsewhere": 0 },
                ],
            }, {
                "id": "plugin:codex:lint-pack@acme-tools",
                "source": { "kind": "plugin", "plugin": "lint-pack", "marketplace": "acme-tools" },
                "place": lint_pack(""),
                "items": [{
                    "id": "plugin:codex:lint-pack@acme-tools/eslint",
                    "kind": "mcpServer",
                    "name": "eslint",
                    "harnesses": [{
                        "harness": "codex",
                        "state": "on",
                        "transport": {
                            "kind": "command",
                            "command": "npx",
                            "args": ["-y", "eslint-mcp@2.0.1"],
                            "env": [],
                        },
                        "definedIn": lint_pack("/.mcp.json"),
                        "managedBy": { "kind": "plugin", "plugin": "lint-pack" },
                        "notPossible": null,
                    }],
                }],
                "counts": [
                    { "harness": "claude", "on": 0, "of": 0, "managedElsewhere": 0 },
                    { "harness": "codex", "on": 0, "of": 0, "managedElsewhere": 1 },
                ],
            }])
        );
    }

    #[test]
    fn a_project_setting_and_a_reason_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let scope = Scope::Project(home.join(names::ACME_WEB));
        let sent = serde_json::to_value(open(&home).inventory(scope)).unwrap();

        let settings = sent["mcpServers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == "settings")
            .unwrap();
        let docs = settings["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "docs-search")
            .unwrap();
        assert_eq!(
            docs["harnesses"][0]["project"],
            json!({
                "everywhere": "on",
                "setHere": "justMe",
                "switch": { "kind": "saves", "sharing": "justMe", "choices": ["justMe"] },
            })
        );
        let opencode = &docs["harnesses"][2];
        assert_eq!(opencode["harness"], "opencode");
        assert_eq!(opencode["notPossible"], "openCodeWouldCopyTheServer");
        let managed = sent["mcpServers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["source"]["plugin"] == "pdf-kit")
            .unwrap();
        assert_eq!(
            managed["items"][0]["harnesses"][0]["managedBy"],
            json!({ "kind": "plugin", "plugin": "pdf-kit" })
        );
    }

    #[test]
    fn a_just_me_mcp_change_to_a_tracked_settings_file_reaches_the_ui_as_shared_through_git() {
        let home = FakeHome::machine();
        let dir = home.join("code/team-app");
        home.write(
            "code/team-app/.mcp.json",
            r#"{ "mcpServers": { "team-search": { "type": "http", "url": "https://search.example/mcp" } } }"#,
        );
        home.write("code/team-app/.claude/settings.local.json", "{}\n");
        for args in [&["init", "-q"][..], &["add", "-f", "."]] {
            let status = home.git(&dir, args).status().expect("git runs");
            assert!(status.success(), "git {args:?}");
        }
        let iskillo = open(&home);
        let project = dir.display().to_string();
        let turn_off = |sharing| {
            turn_in(
                &iskillo,
                "team-search",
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
    fn a_codex_project_change_reaches_the_ui_as_choose_shared_until_it_is_chosen() {
        let home = FakeHome::machine();
        let iskillo = open(&home);
        let project = home.join("code/acme-web").display().to_string();
        let turn_off = |sharing| {
            turn_in(
                &iskillo,
                "acme-search",
                Harness::Codex,
                false,
                Some(&project),
                sharing,
            )
        };

        let refused = serde_json::to_value(turn_off(None).expect_err("refused")).unwrap();

        assert_eq!(refused["kind"], "choose-shared");
        assert_eq!(refused["harness"], "codex");
        let file = refused["file"].as_str().unwrap();
        assert!(file.ends_with("config.toml"), "{file}");
        let entry = turn_off(Some(Sharing::SharedViaGit)).expect("saves shared via git");
        assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    }

    #[test]
    fn an_mcp_switch_change_and_a_refusal_reach_the_ui() {
        let home = FakeHome::machine();
        let iskillo = open(&home);

        let entry = turn_in(
            &iskillo,
            "settings/weather",
            Harness::Codex,
            false,
            None,
            None,
        )
        .expect("turns off");
        let sent = serde_json::to_value(&entry).unwrap();
        assert_eq!(
            sent["steps"][0]["change"],
            json!({ "kind": "turnOff", "item": "weather" })
        );
        assert_eq!(sent["steps"][0]["harness"], "codex");

        let refused = turn_in(
            &iskillo,
            "settings/weather",
            Harness::ClaudeCode,
            false,
            None,
            None,
        )
        .expect_err("refused");
        assert_eq!(
            serde_json::to_value(refused).unwrap(),
            json!({
                "kind": "other",
                "message": "Claude Code can't turn weather on or off here: Claude Code turns MCP servers off one project at a time",
            })
        );
    }

    #[test]
    fn no_mcp_switch_the_ui_is_sent_quotes_a_broken_settings_file() {
        use crate::broken_settings::{assert_clean, home, projects};
        let home = home();
        let iskillo = open(&home);

        for project in projects(&home) {
            let project = project.as_deref();
            let scope = match project {
                None => Scope::Global,
                Some(folder) => Scope::Project(PathBuf::from(folder)),
            };
            let inventory = iskillo.inventory(scope);
            for server in inventory.all_mcp_servers() {
                for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
                    for sharing in [None, Some(Sharing::JustMe), Some(Sharing::SharedViaGit)] {
                        for on in [true, false] {
                            let turned =
                                turn_in(&iskillo, &server.id, harness, on, project, sharing);
                            assert_clean("set_mcp_state", &turned);
                        }
                    }
                }
            }
        }
    }
}
