//! Tauri commands the UI calls through `invoke`. Keep each one a thin wrapper
//! over `iskillo-core`: translate arguments and results, nothing more. The UI
//! side of each command lives in `app/ui/src/bridge/core.ts`.

use crate::checks::{CheckFailure, CheckResult, Checks, ReadFailure};
use crate::explain::{self, ExplainFailure};
use iskillo_core::safety::FileContents;
use iskillo_core::{Detection, Environment, Iskillo};
use iskillo_core::{Explanation, Harness};
use std::sync::Arc;
use tauri::State;

/// What the commands share: the core, opened once over this machine, and
/// the Safety Checks run so far.
pub struct AppState {
    /// The core, or why it couldn't open.
    iskillo: Result<Arc<Iskillo>, String>,
    checks: Arc<Checks>,
}

impl AppState {
    /// Opens the core over this machine's home folder and network.
    pub fn for_this_machine() -> AppState {
        let iskillo = Environment::for_this_machine()
            .and_then(Iskillo::new)
            .map(Arc::new)
            .map_err(|e| e.to_string());
        AppState {
            iskillo,
            checks: Arc::new(Checks::default()),
        }
    }

    /// The checks run so far, for later commands (Install, Explain this).
    pub fn checks(&self) -> &Checks {
        &self.checks
    }
}

/// The version of iskillo's core.
#[tauri::command]
pub fn core_version() -> String {
    iskillo_core::VERSION.to_owned()
}

/// Runs a Safety Check on a GitHub link, off the UI thread, and keeps the
/// checked copy under the returned id.
#[tauri::command]
pub async fn check_source(
    link: String,
    state: State<'_, AppState>,
) -> Result<CheckResult, CheckFailure> {
    let iskillo = state
        .iskillo
        .clone()
        .map_err(|message| CheckFailure::Other { message })?;
    let checks = state.checks.clone();
    tauri::async_runtime::spawn_blocking(move || checks.run(&iskillo, &link))
        .await
        .map_err(|e| CheckFailure::Other {
            message: e.to_string(),
        })?
}

/// Reads one file from a kept check's copy, read-only. Refuses any path that
/// could leave the copy.
#[tauri::command]
pub async fn read_checked_file(
    id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<FileContents, ReadFailure> {
    let checks = state.checks.clone();
    tauri::async_runtime::spawn_blocking(move || checks.read_file(&id, &path))
        .await
        .map_err(|e| ReadFailure::Other {
            message: e.to_string(),
        })?
}

/// The AI tool Explain this would use: `harness` if given and usable, or the
/// first found of Claude Code and Codex. Off the UI thread: it asks each tool
/// for its version.
#[tauri::command]
pub async fn explain_harness(
    harness: Option<Harness>,
    state: State<'_, AppState>,
) -> Result<Harness, ExplainFailure> {
    let iskillo = state
        .iskillo
        .clone()
        .map_err(|message| ExplainFailure::Other { message })?;
    tauri::async_runtime::spawn_blocking(move || explain::explain_harness(&iskillo, harness))
        .await
        .map_err(|e| ExplainFailure::Other {
            message: e.to_string(),
        })?
}

/// Explain this for a kept check: asks the AI tool (`harness`, or the default)
/// to explain the checked copy, read-only and with no tools. Off the UI
/// thread: it can take up to the core's time limit. An id that's no longer
/// kept fails as `unknown-check`, so the UI can offer to check again.
#[tauri::command]
pub async fn explain_check(
    id: String,
    harness: Option<Harness>,
    state: State<'_, AppState>,
) -> Result<Explanation, ExplainFailure> {
    let iskillo = state
        .iskillo
        .clone()
        .map_err(|message| ExplainFailure::Other { message })?;
    let checks = state.checks.clone();
    tauri::async_runtime::spawn_blocking(move || checks.explain(&iskillo, &id, harness))
        .await
        .map_err(|e| ExplainFailure::Other {
            message: e.to_string(),
        })?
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
