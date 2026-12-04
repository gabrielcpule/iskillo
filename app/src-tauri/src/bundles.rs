//! Tauri command for the Bundles tab: a thin wrapper over the core's
//! `Iskillo::bundles`. A card's Skill, MCP server and Plugin parts switch
//! with the existing `set_skill_state`, `set_mcp_state` and
//! `set_plugin_state` commands; nothing here writes. The UI side lives in
//! `app/ui/src/bridge/core.ts` (`listBundles`).

use crate::commands::AppState;
use iskillo_core::bundles::Bundles;
use iskillo_core::{Iskillo, Scope};
use std::path::PathBuf;
use tauri::State;

/// The Bundles everywhere, or in the Project in `project`. Reads only; off
/// the main thread, since it reads the inventory and every Plugin.
#[tauri::command]
pub async fn list_bundles(
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<Bundles, String> {
    let iskillo = state
        .iskillo()
        .ok_or_else(|| "iskillo couldn't open your home folder".to_owned())?;
    tauri::async_runtime::spawn_blocking(move || bundles_in(&iskillo, project.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

pub fn bundles_in(iskillo: &Iskillo, project: Option<&str>) -> Bundles {
    iskillo.bundles(match project {
        None => Scope::Global,
        Some(folder) => Scope::Project(PathBuf::from(folder)),
    })
}
