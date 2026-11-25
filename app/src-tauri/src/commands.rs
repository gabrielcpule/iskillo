//! Tauri commands the UI calls through `invoke`. Keep each one a thin wrapper
//! over `iskillo-core`: translate arguments and results, nothing more. The UI
//! side of each command lives in `app/ui/src/bridge/core.ts`.

use crate::checks::{CheckFailure, CheckResult, Checks, ReadFailure};
use iskillo_core::safety::FileContents;
use iskillo_core::{Environment, Iskillo};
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_version_is_the_core_crates_version() {
        // The app and the core share the workspace version.
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }
}
