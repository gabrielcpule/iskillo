//! Tauri commands the UI calls through `invoke`. Keep each one a thin wrapper
//! over `iskillo-core`: translate arguments and results, nothing more. The UI
//! side of each command lives in `app/ui/src/bridge/core.ts`.

use iskillo_core::{Detection, Environment, Inventory, Iskillo, Scope};

/// The version of iskillo's core.
#[tauri::command]
pub fn core_version() -> String {
    iskillo_core::VERSION.to_owned()
}

/// The AI tools on this computer (see `Iskillo::detect_harnesses`).
///
/// Asking each Harness for its version starts processes, so this runs off the
/// main thread to keep the window responsive.
#[tauri::command]
pub async fn detect_tools() -> Result<Detection, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let environment = Environment::for_this_machine().map_err(|e| e.to_string())?;
        detect_in(environment)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn detect_in(environment: Environment) -> Result<Detection, String> {
    let iskillo = Iskillo::new(environment).map_err(|e| e.to_string())?;
    Ok(iskillo.detect_harnesses())
}

/// The Skills each AI tool loads everywhere, grouped by Source (see
/// `Iskillo::inventory`). Reads only. Off the main thread: it walks folders.
#[tauri::command]
pub async fn list_inventory() -> Result<Inventory, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let environment = Environment::for_this_machine().map_err(|e| e.to_string())?;
        inventory_in(environment)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn inventory_in(environment: Environment) -> Result<Inventory, String> {
    let iskillo = Iskillo::new(environment).map_err(|e| e.to_string())?;
    Ok(iskillo.inventory(Scope::Global))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_testkit::FakeHome;
    use serde_json::json;

    #[test]
    fn core_version_is_the_core_crates_version() {
        // The app and the core share the workspace version.
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn detected_tools_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::builder().codex().build();
        home.write(".kiro/settings/mcp.json", "{}\n");

        let detection = detect_in(Environment::stand_in(home.path())).expect("detects");
        let sent = serde_json::to_value(&detection).expect("serializes");

        let sep = std::path::MAIN_SEPARATOR;
        let codex_config = home.join(".codex/config.toml");
        let kiro = home.join(".kiro");
        assert_eq!(
            sent,
            json!({
                "harnesses": [
                    {
                        "harness": "claude",
                        "installed": false,
                        "version": null,
                        "config": [],
                        "installUrl": "https://code.claude.com/docs/en/setup",
                    },
                    {
                        "harness": "codex",
                        "installed": true,
                        "version": null,
                        "config": [{
                            "path": codex_config,
                            "shown": format!("~{sep}.codex{sep}config.toml"),
                        }],
                        "installUrl": "https://developers.openai.com/codex/cli",
                    },
                    {
                        "harness": "opencode",
                        "installed": false,
                        "version": null,
                        "config": [],
                        "installUrl": "https://opencode.ai/docs/",
                    },
                ],
                "unsupported": [
                    { "name": "Kiro", "folder": { "path": kiro, "shown": format!("~{sep}.kiro") } },
                ],
            })
        );
    }

    #[test]
    fn the_inventory_reaches_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::empty();
        home.write(
            ".orchestra/skills/01-data-tools/chart-maker/SKILL.md",
            "---\nname: chart-maker\ndescription: Turn a table into a chart.\n---\n",
        );
        home.link_dir(
            ".claude/skills/chart-maker",
            iskillo_testkit::LinkTarget::InHome(".orchestra/skills/01-data-tools/chart-maker"),
        );
        home.link_dir(
            ".claude/skills/gone",
            iskillo_testkit::LinkTarget::InHome(".orchestra/skills/gone"),
        );
        home.write(
            ".claude/settings.json",
            r#"{ "skillOverrides": { "chart-maker": "off" } }"#,
        );

        let inventory = inventory_in(Environment::stand_in(home.path())).expect("reads");
        let mut sent = serde_json::to_value(&inventory).expect("serializes");
        // Where a link points is written by the OS (junctions differ on Windows).
        sent["problems"][0]["target"] = json!("<target>");

        let sep = std::path::MAIN_SEPARATOR;
        let shown = |rel: &str| format!("~{sep}{}", rel.replace('/', &sep.to_string()));
        assert_eq!(
            sent,
            json!({
                "scope": "global",
                "harnesses": ["claude"],
                "skills": [{
                    "id": "orchestra",
                    "source": { "kind": "orchestra" },
                    "place": { "path": home.join(".orchestra/skills"), "shown": shown(".orchestra/skills") },
                    "items": [{
                        "id": "orchestra/chart-maker",
                        "kind": "skill",
                        "name": "chart-maker",
                        "description": "Turn a table into a chart.",
                        "category": "01-data-tools",
                        "folder": {
                            "path": home.join(".orchestra/skills/01-data-tools/chart-maker"),
                            "shown": shown(".orchestra/skills/01-data-tools/chart-maker"),
                        },
                        "harnesses": [{
                            "harness": "claude",
                            "state": "off",
                            "placement": "linked",
                            "seenAt": [{
                                "path": home.join(".claude/skills/chart-maker"),
                                "shown": shown(".claude/skills/chart-maker"),
                            }],
                        }],
                    }],
                    "counts": [{ "harness": "claude", "on": 0, "of": 1, "managedElsewhere": 0 }],
                }],
                "problems": [{
                    "kind": "danglingLink",
                    "harness": "claude",
                    "link": { "path": home.join(".claude/skills/gone"), "shown": shown(".claude/skills/gone") },
                    "target": "<target>",
                }],
            })
        );
    }
}
