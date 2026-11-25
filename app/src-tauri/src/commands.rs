//! Tauri commands the UI calls through `invoke`. Keep each one a thin wrapper
//! over `iskillo-core`: translate arguments and results, nothing more. The UI
//! side of each command lives in `app/ui/src/bridge/core.ts`.

use iskillo_core::{Detection, Environment, Iskillo};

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
}
