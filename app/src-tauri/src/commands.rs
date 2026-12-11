//! Tauri commands the UI calls through `invoke`. Keep each one a thin wrapper
//! over `iskillo-core`: translate arguments and results, nothing more. The UI
//! side of each command lives in `app/ui/src/bridge/core.ts`.

use crate::checks::{CheckFailure, CheckResult, Checks, ReadFailure};
use crate::explain::{self, ExplainFailure};
use crate::install::{self, InstallFailure};
use crate::shown::{Shown, ShownPlans};
use crate::uninstall::{self, UninstallFailure};
use crate::updates::{UpdateStatus, Updates};
use iskillo_core::ShownEntry;
use iskillo_core::inventory::Listing;
use iskillo_core::safety::FileContents;
use iskillo_core::{ActivityEntry, Explanation, Harness, ItemDetail, ItemUpdates, SearchResults};
use iskillo_core::{Detection, Environment, Inventory, Iskillo, Projects, Scope, Sharing};
use iskillo_core::{InstallChoices, InstallPlan, UninstallPlan};
use iskillo_core::{LoadedSettings, Plan, Settings, SettingsError, TurnError, WriteError};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

/// What the commands share: the core, opened once over this machine, the
/// Safety Checks run so far, and the plans shown (kept here, never sent
/// whole to the webview: #79).
pub struct AppState {
    /// The core, or why it couldn't open.
    iskillo: Result<Arc<Iskillo>, String>,
    checks: Arc<Checks>,
    updates: Arc<Updates>,
    shown: Arc<ShownPlans>,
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
            updates: Arc::new(Updates::default()),
            shown: Arc::new(ShownPlans::default()),
        }
    }

    /// The core, if it opened.
    pub fn iskillo(&self) -> Option<Arc<Iskillo>> {
        self.iskillo.clone().ok()
    }

    /// The launch-time update check's result.
    pub fn updates(&self) -> Arc<Updates> {
        self.updates.clone()
    }

    /// The checks run so far, for later commands (Install, Explain this).
    pub fn checks(&self) -> &Checks {
        &self.checks
    }

    /// The plans shown so far, by the number the webview sends back.
    pub fn shown(&self) -> Arc<ShownPlans> {
        self.shown.clone()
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

/// Searches every catalog at once (skills.sh, the MCP Registry, the plugin
/// marketplaces), off the UI thread. Each catalog's outcome comes back with
/// the results, so one that failed never hides the others.
#[tauri::command]
pub async fn search(query: String, state: State<'_, AppState>) -> Result<SearchResults, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || iskillo.search(&query))
        .await
        .map_err(|e| e.to_string())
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

/// iskillo's settings (see `Iskillo::settings`): the defaults, plus a
/// problem to show, when the saved file can't be used.
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<LoadedSettings, String> {
    let iskillo = state.iskillo.clone()?;
    Ok(settings_of(&iskillo))
}

fn settings_of(iskillo: &Iskillo) -> LoadedSettings {
    iskillo.settings()
}

/// Why `save_settings` didn't save, as kinds the UI words itself.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SettingsFailure {
    /// That AI tool can't run Explain this (OpenCode).
    NotOffered { harness: Harness },
    /// The file couldn't be written, or the core didn't open.
    Other { message: String },
}

/// Saves iskillo's settings to its own data folder.
#[tauri::command]
pub fn save_settings(
    settings: Settings,
    state: State<'_, AppState>,
) -> Result<(), SettingsFailure> {
    let iskillo = state
        .iskillo
        .clone()
        .map_err(|message| SettingsFailure::Other { message })?;
    save_settings_in(&iskillo, settings)
}

fn save_settings_in(iskillo: &Iskillo, settings: Settings) -> Result<(), SettingsFailure> {
    iskillo
        .save_settings(&settings)
        .map_err(|error| match error {
            SettingsError::NotOffered { harness } => SettingsFailure::NotOffered { harness },
            other => SettingsFailure::Other {
                message: other.to_string(),
            },
        })
}

/// What the launch-time update check found so far.
#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> UpdateStatus {
    state.updates.status()
}

/// The last Item Update check's results, without asking anything (see
/// `Iskillo::item_updates`). `None` when there has been no check. Off the UI
/// thread: it reads the inventory to name each result's rows.
#[tauri::command]
pub async fn item_updates(state: State<'_, AppState>) -> Result<Option<ItemUpdates>, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || iskillo.item_updates())
        .await
        .map_err(|e| e.to_string())
}

/// Checks for Item Updates now, whatever the launch-time setting says (the
/// user asked), keeps the results and returns them as `item_updates` would.
/// Off the UI thread: it asks GitHub. Never applies an Update.
#[tauri::command]
pub async fn check_item_updates(state: State<'_, AppState>) -> Result<Option<ItemUpdates>, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || {
        iskillo.check_item_updates().map_err(|e| e.to_string())?;
        Ok(iskillo.item_updates())
    })
    .await
    .map_err(|e| e.to_string())?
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

/// The Skills each AI tool loads everywhere, or in the Project in `project`,
/// grouped by Source (see `Iskillo::inventory`). Reads only. Off the main
/// thread: it walks folders.
#[tauri::command]
pub async fn list_inventory(
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<Inventory, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || inventory_in(&iskillo, project.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
fn inventory_of(iskillo: &Iskillo) -> Inventory {
    inventory_in(iskillo, None)
}

fn inventory_in(iskillo: &Iskillo, project: Option<&str>) -> Inventory {
    iskillo.inventory(scope_of(project))
}

/// Everywhere, or the Project in `folder`.
fn scope_of(folder: Option<&str>) -> Scope {
    match folder {
        None => Scope::Global,
        Some(folder) => Scope::Project(PathBuf::from(folder)),
    }
}

/// Why a switch change wasn't made. Nothing was written in either case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TurnFailure {
    /// `file` (one of `harness`'s settings files) changed outside iskillo
    /// after the change was planned, and planning it again wasn't obviously
    /// safe. The UI says so, shows the current state, and asks to try again.
    ChangedOutside {
        harness: Option<Harness>,
        file: String,
    },
    /// A Just-me change, but the Project's Just-me file (`file`) is tracked
    /// by git, so it reaches the team. The UI says so and offers to save the
    /// change Shared via git instead.
    SharedThroughGit { file: String },
    /// In a Project, `harness` can save the change only in `file`, which the
    /// team shares through git, and the user hasn't chosen Shared via git
    /// (ADR 0006). Nothing was written; the UI asks, naming the file, and
    /// asks again with Shared via git.
    ChooseShared { harness: Harness, file: String },
    /// `harness` knows `others` by the same name as `skill` (Claude Code:
    /// their folder names), so switching `skill` would switch them too.
    SameName {
        harness: Harness,
        skill: String,
        others: Vec<String>,
        on: bool,
    },
    /// `file` lists `skill` a way iskillo never writes (Claude Code's
    /// "name only" or "only when you ask for it"); it's left to `/skills`.
    SetInClaudeCode {
        skill: String,
        listing: Listing,
        file: String,
    },
    /// The organization's settings decide whether `skill` is on.
    SetByOrganization { harness: Harness, skill: String },
    /// A bulk change: the setup changed since the change was shown (another
    /// tool, a person, or an earlier change), so it would now do something
    /// else. The UI shows the current setup to look again.
    ChangedSinceShown,
    /// A bulk change with nothing left to change.
    NothingToChange,
    /// Anything else, in the core's words.
    Other { message: String },
}

impl TurnFailure {
    /// The failure for `plan`'s refusal `error`.
    pub fn of(plan: &Plan, error: WriteError) -> TurnFailure {
        match error {
            WriteError::ChangedSincePlanned { file } => TurnFailure::ChangedOutside {
                harness: plan.harness_of(&file),
                file,
            },
            WriteError::SharedThroughGit { file } => TurnFailure::SharedThroughGit { file },
            other => TurnFailure::Other {
                message: other.to_string(),
            },
        }
    }

    /// The failure for a change that couldn't be planned.
    pub(crate) fn not_planned(error: TurnError) -> TurnFailure {
        match error {
            TurnError::SharedThroughGit { file } => TurnFailure::SharedThroughGit { file },
            TurnError::SharedNotChosen { harness, file } => {
                TurnFailure::ChooseShared { harness, file }
            }
            TurnError::SameNameAsOthers {
                item,
                harness,
                on,
                others,
            } => TurnFailure::SameName {
                harness,
                skill: item,
                others,
                on,
            },
            TurnError::SetInClaudeCode {
                item,
                listing,
                file,
            } => TurnFailure::SetInClaudeCode {
                skill: item,
                listing,
                file,
            },
            TurnError::SetByOrganization { item, harness } => TurnFailure::SetByOrganization {
                harness,
                skill: item,
            },
            other => TurnFailure::other(other),
        }
    }

    fn other(error: impl ToString) -> TurnFailure {
        TurnFailure::Other {
            message: error.to_string(),
        }
    }
}

/// Turns one Skill (by inventory id) on or off for one AI tool everywhere,
/// or in the Project in `project` (saved as `sharing`, or the AI tool's
/// default there: Just me where it can): plans the change, then applies
/// exactly that plan through the core's safe-write pipeline. If a file
/// changed outside iskillo since planning, the core plans again only when
/// that's obviously safe (see `Iskillo::apply_replanning`). Returns the
/// Activity entry, for the toast's Undo.
#[tauri::command]
pub async fn set_skill_state(
    item_id: String,
    harness: Harness,
    on: bool,
    project: Option<String>,
    sharing: Option<Sharing>,
    state: State<'_, AppState>,
) -> Result<ShownEntry, TurnFailure> {
    let iskillo = state.iskillo.clone().map_err(TurnFailure::other)?;
    tauri::async_runtime::spawn_blocking(move || {
        turn_in(&iskillo, &item_id, harness, on, project.as_deref(), sharing)
    })
    .await
    .map_err(TurnFailure::other)?
    .map(ShownEntry::from)
}

#[cfg(test)]
fn turn(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
    on: bool,
) -> Result<ActivityEntry, TurnFailure> {
    turn_in(iskillo, item_id, harness, on, None, None)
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
        let scope = scope_of(project);
        match sharing {
            Some(sharing) => iskillo.plan_turn_as(item_id, harness, scope, on, sharing),
            None => iskillo.plan_turn(item_id, harness, scope, on),
        }
    };
    let plan = plan_it(iskillo).map_err(TurnFailure::not_planned)?;
    iskillo
        .apply_replanning(&plan, plan_it)
        .map_err(|error| TurnFailure::of(&plan, error))
}

/// "Use Everywhere setting": drops the Project's own setting for one Skill
/// in one AI tool, through the safe-write pipeline (planning again only when
/// that's obviously safe, as for a switch). Returns the Activity entry, for
/// the toast's Undo.
#[tauri::command]
pub async fn use_everywhere(
    item_id: String,
    harness: Harness,
    project: String,
    sharing: Option<Sharing>,
    state: State<'_, AppState>,
) -> Result<ShownEntry, TurnFailure> {
    let iskillo = state.iskillo.clone().map_err(TurnFailure::other)?;
    tauri::async_runtime::spawn_blocking(move || {
        use_everywhere_in(&iskillo, &item_id, harness, &project, sharing)
    })
    .await
    .map_err(TurnFailure::other)?
    .map(ShownEntry::from)
}

fn use_everywhere_in(
    iskillo: &Iskillo,
    item_id: &str,
    harness: Harness,
    project: &str,
    sharing: Option<Sharing>,
) -> Result<ActivityEntry, TurnFailure> {
    // Shared via git chosen: the user agreed to change the team's files.
    let plan_it = |iskillo: &Iskillo| {
        let scope = scope_of(Some(project));
        if sharing == Some(Sharing::SharedViaGit) {
            iskillo.plan_use_everywhere_shared(item_id, harness, scope)
        } else {
            iskillo.plan_use_everywhere(item_id, harness, scope)
        }
    };
    let plan = plan_it(iskillo).map_err(TurnFailure::not_planned)?;
    iskillo
        .apply_replanning(&plan, plan_it)
        .map_err(|error| TurnFailure::of(&plan, error))
}

/// Why `item_detail` has nothing to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DetailFailure {
    /// There's no such Item (any more): it was uninstalled, or its folder went.
    NotFound,
    /// The core didn't open, or the read failed.
    Other { message: String },
}

/// One Item's page (see `Iskillo::item_detail`): its switches per AI tool
/// and Scope, Compatibility, how it gets to each AI tool and who manages it.
/// `project` is the Project it was opened from, which a Project's own Item
/// needs. Reads only; off the main thread, since it reads every Project.
#[tauri::command]
pub async fn item_detail(
    item_id: String,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<ItemDetail, DetailFailure> {
    let iskillo = state
        .iskillo
        .clone()
        .map_err(|message| DetailFailure::Other { message })?;
    tauri::async_runtime::spawn_blocking(move || {
        item_detail_in(&iskillo, &item_id, project.as_deref())
    })
    .await
    .map_err(|e| DetailFailure::Other {
        message: e.to_string(),
    })?
}

fn item_detail_in(
    iskillo: &Iskillo,
    item_id: &str,
    project: Option<&str>,
) -> Result<ItemDetail, DetailFailure> {
    iskillo
        .item_detail(item_id, scope_of(project))
        .ok_or(DetailFailure::NotFound)
}

/// The user's Projects (see `Iskillo::projects`). Reads only; off the main
/// thread, since it reads several Harnesses' records.
#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> Result<Projects, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || iskillo.projects())
        .await
        .map_err(|e| e.to_string())
}

/// Adds a Project folder, kept in iskillo's data folder. Returns the
/// Projects as they are now.
#[tauri::command]
pub async fn add_project(folder: String, state: State<'_, AppState>) -> Result<Projects, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || {
        iskillo
            .add_project(Path::new(&folder))
            .map(|()| iskillo.projects())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Pins a Project to the top of the list, or unpins it. Returns the
/// Projects as they are now.
#[tauri::command]
pub async fn pin_project(
    folder: String,
    pinned: bool,
    state: State<'_, AppState>,
) -> Result<Projects, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || {
        iskillo
            .pin_project(Path::new(&folder), pinned)
            .map(|()| iskillo.projects())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Every change iskillo made, newest first (see `Iskillo::activity`).
#[tauri::command]
pub async fn list_activity(state: State<'_, AppState>) -> Result<Vec<ShownEntry>, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || iskillo.activity().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
        .map(|entries| entries.into_iter().map(ShownEntry::from).collect())
}

/// Undoes one Activity entry and only that change (see `Iskillo::undo`).
/// Returns the entry, now marked undone, or why it was refused.
#[tauri::command]
pub async fn undo_activity(id: u64, state: State<'_, AppState>) -> Result<ShownEntry, String> {
    let iskillo = state.iskillo.clone()?;
    tauri::async_runtime::spawn_blocking(move || iskillo.undo(id).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
        .map(ShownEntry::from)
}

/// The impact preview of uninstalling the Skill `item_id` (see
/// `Iskillo::plan_uninstall`): every AI tool and file it changes, and what
/// stays, without any file's text, numbered for `uninstall`. Reads only; off
/// the UI thread, since it reads every Project.
#[tauri::command]
pub async fn plan_uninstall(
    item_id: String,
    state: State<'_, AppState>,
) -> Result<Shown<UninstallPlan>, UninstallFailure> {
    let iskillo = state.iskillo.clone().map_err(UninstallFailure::other)?;
    let shown = state.shown();
    tauri::async_runtime::spawn_blocking(move || {
        uninstall::plan_uninstall(&iskillo, &shown, &item_id)
    })
    .await
    .map_err(UninstallFailure::other)?
}

/// Uninstalls exactly what the preview numbered `shown` showed (see
/// `Iskillo::uninstall`): planned again, and refused as `changed-outside` if
/// anything changed since, or `changed-since-shown` if the app no longer has
/// that preview. Returns the one Activity entry.
#[tauri::command]
pub async fn uninstall(
    shown: u64,
    state: State<'_, AppState>,
) -> Result<ShownEntry, UninstallFailure> {
    let iskillo = state.iskillo.clone().map_err(UninstallFailure::other)?;
    let kept = state.shown();
    tauri::async_runtime::spawn_blocking(move || uninstall::uninstall(&iskillo, &kept, shown))
        .await
        .map_err(UninstallFailure::other)?
        .map(ShownEntry::from)
}

/// Plans installing a Skill from a kept check's copy (see
/// `Iskillo::plan_install`): what the Install dialog shows, without any
/// file's text, numbered for `install`. Reads only; off the UI thread. An id
/// that's no longer kept fails as `unknown-check`, so the UI can ask to check
/// again.
#[tauri::command]
pub async fn plan_install(
    check_id: String,
    choices: InstallChoices,
    state: State<'_, AppState>,
) -> Result<Shown<InstallPlan>, InstallFailure> {
    let iskillo = state.iskillo.clone().map_err(InstallFailure::other)?;
    let checks = state.checks.clone();
    let shown = state.shown();
    tauri::async_runtime::spawn_blocking(move || {
        install::plan_install(&iskillo, &checks, &shown, &check_id, &choices)
    })
    .await
    .map_err(InstallFailure::other)?
}

/// Installs exactly the plan the Install dialog showed as number `shown`,
/// from the same kept check's copy (see `Iskillo::install`): refuses as
/// `changed-outside` if a file changed meanwhile, or `changed-since-shown`
/// if the app no longer has that plan. Returns the Activity entry, for the
/// toast's Undo.
#[tauri::command]
pub async fn install(
    check_id: String,
    shown: u64,
    state: State<'_, AppState>,
) -> Result<ShownEntry, InstallFailure> {
    let iskillo = state.iskillo.clone().map_err(InstallFailure::other)?;
    let checks = state.checks.clone();
    let kept = state.shown();
    tauri::async_runtime::spawn_blocking(move || {
        install::install(&iskillo, &checks, &kept, &check_id, shown)
    })
    .await
    .map_err(InstallFailure::other)?
    .map(ShownEntry::from)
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
    fn settings_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::empty();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        assert_eq!(
            serde_json::to_value(settings_of(&iskillo)).unwrap(),
            json!({
                "settings": { "explainHarness": null, "checkForUpdates": true },
                "problem": null,
            })
        );

        let chosen: Settings =
            serde_json::from_value(json!({ "explainHarness": "codex", "checkForUpdates": false }))
                .expect("the UI's settings parse");
        save_settings_in(&iskillo, chosen).expect("saves");
        assert_eq!(
            serde_json::to_value(settings_of(&iskillo)).unwrap()["settings"],
            json!({ "explainHarness": "codex", "checkForUpdates": false })
        );
    }

    #[test]
    fn a_refused_setting_reaches_the_ui_as_a_kind_it_can_word() {
        let home = FakeHome::empty();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let opencode: Settings = serde_json::from_value(
            json!({ "explainHarness": "opencode", "checkForUpdates": true }),
        )
        .unwrap();

        let failure = save_settings_in(&iskillo, opencode).expect_err("refused");

        assert_eq!(
            serde_json::to_value(failure).unwrap(),
            json!({ "kind": "not-offered", "harness": "opencode" })
        );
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
        // Codex is on the machine but can't see Orchestra's folder.
        home.write(".codex/config.toml", "");

        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let inventory = inventory_of(&iskillo);
        let mut sent = serde_json::to_value(&inventory).expect("serializes");
        // Where a link points is written by the OS (junctions differ on Windows).
        sent["problems"][0]["target"] = json!("<target>");

        let sep = std::path::MAIN_SEPARATOR;
        let shown = |rel: &str| format!("~{sep}{}", rel.replace('/', &sep.to_string()));
        assert_eq!(
            sent,
            json!({
                "scope": "global",
                "harnesses": ["claude", "codex"],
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
                        "unseen": [{ "harness": "codex", "reason": { "kind": "orchestraFolder" } }],
                    }],
                    "counts": [
                        { "harness": "claude", "on": 0, "of": 1, "managedElsewhere": 0 },
                        { "harness": "codex", "on": 0, "of": 0, "managedElsewhere": 0 },
                    ],
                }],
                "mcpServers": [],
                "problems": [{
                    "kind": "danglingLink",
                    "harness": "claude",
                    "link": { "path": home.join(".claude/skills/gone"), "shown": shown(".claude/skills/gone") },
                    "target": "<target>",
                }],
                "seenTwice": [
                    { "harness": "claude", "skills": 0 },
                    { "harness": "codex", "skills": 0 },
                ],
            })
        );
    }

    #[test]
    fn opencodes_column_and_its_switch_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::empty();
        home.write(
            ".agents/skills/chart-maker/SKILL.md",
            "---\nname: chart-maker\ndescription: Turn a table into a chart.\n---\n",
        );
        home.link_dir(
            ".claude/skills/chart-maker",
            iskillo_testkit::LinkTarget::InHome(".agents/skills/chart-maker"),
        );
        let original = "{\n  // mine\n  \"theme\": \"system\",\n}\n";
        home.write(".config/opencode/opencode.jsonc", original);
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let sent = serde_json::to_value(inventory_of(&iskillo)).expect("serializes");
        assert_eq!(sent["harnesses"], json!(["claude", "opencode"]));
        let entry = &sent["skills"][0]["items"][0]["harnesses"][1];
        assert_eq!(entry["harness"], "opencode");
        assert_eq!(entry["state"], "on");
        assert_eq!(entry["placement"], "native");
        assert_eq!(entry["seenAt"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            sent["seenTwice"],
            json!([{ "harness": "claude", "skills": 0 }, { "harness": "opencode", "skills": 1 }])
        );

        let entry =
            turn(&iskillo, "library/chart-maker", Harness::OpenCode, false).expect("turns off");
        let sent = serde_json::to_value(ShownEntry::from(entry.clone())).expect("serializes");
        assert_eq!(sent["steps"][0]["harness"], "opencode");
        assert_eq!(sent["files"][0]["format"], "jsonc");
        // The keys' values stay in the core (#79).
        assert_eq!(sent["files"][0].get("edits"), None);
        assert_eq!(
            entry.files[0].edits[0].after,
            Some(json!({ "action": "skill", "resource": "chart-maker", "effect": "deny" }))
        );
        iskillo.undo(entry.id).expect("undoes");
        assert_eq!(
            std::fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap(),
            original
        );
    }

    #[test]
    fn a_switch_change_and_its_undo_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::empty();
        home.write(
            ".claude/skills/chart-maker/SKILL.md",
            "---\nname: chart-maker\ndescription: Turn a table into a chart.\n---\n",
        );
        let original = "{\n  \"skillOverrides\": {\n    \"chart-maker\": \"off\"\n  }\n}\n";
        home.write(".claude/settings.json", original);
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let entry =
            turn(&iskillo, "folder/chart-maker", Harness::ClaudeCode, true).expect("turns on");
        // As set_skill_state sends it: without the keys' values (#79).
        let sent = serde_json::to_value(ShownEntry::from(entry.clone())).expect("serializes");

        let sep = std::path::MAIN_SEPARATOR;
        let settings = json!({
            "path": home.join(".claude/settings.json"),
            "shown": format!("~{sep}.claude{sep}settings.json"),
        });
        assert_eq!(
            sent,
            json!({
                "id": 1,
                "at": "2026-11-25T00:00:00Z",
                "summary": "Turn on chart-maker in Claude Code everywhere.",
                "steps": [{
                    "harness": "claude",
                    "change": { "kind": "turnOn", "item": "chart-maker" },
                    "file": settings,
                    "sharing": null,
                }],
                "files": [{
                    "file": settings,
                    "format": "json",
                    "backup": "backups/1/0-settings.json.before",
                    "written": "backups/1/0-settings.json.after",
                }],
                "undoneAt": null,
            })
        );

        let undone = iskillo.undo(entry.id).expect("undoes");
        assert_eq!(
            serde_json::to_value(&undone).unwrap()["undoneAt"],
            "2026-11-25T00:00:00Z"
        );
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            original
        );
        let refused = turn(&iskillo, "folder/no-such", Harness::ClaudeCode, false);
        assert_eq!(
            serde_json::to_value(refused.expect_err("refused")).unwrap(),
            json!({ "kind": "other", "message": "there's no skill folder/no-such" })
        );
    }

    #[test]
    fn a_claude_code_switch_iskillo_wont_make_reaches_the_ui_as_a_kind_it_can_word() {
        let skill = |home: &FakeHome, folder: &str, name: &str| {
            home.write(
                &format!(".claude/skills/{folder}/SKILL.md"),
                &format!("---\nname: {name}\n---\n"),
            );
        };
        let failure = |home: &FakeHome, on: bool| {
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let refused = turn(&iskillo, "folder/awq", Harness::ClaudeCode, on);
            serde_json::to_value(refused.expect_err("refused")).unwrap()
        };
        let sep = std::path::MAIN_SEPARATOR;

        // Another Skill's folder name is this one's leftover key.
        let home = FakeHome::empty();
        skill(&home, "awq", "awq-quantization");
        skill(&home, "awq-quantization", "quantize-helper");
        home.write(
            ".claude/settings.json",
            r#"{ "skillOverrides": { "awq": "off", "awq-quantization": "off" } }"#,
        );
        assert_eq!(
            failure(&home, true),
            json!({
                "kind": "same-name",
                "harness": "claude",
                "skill": "awq-quantization",
                "others": ["quantize-helper"],
                "on": true,
            })
        );

        // A value iskillo never writes.
        let home = FakeHome::empty();
        skill(&home, "awq", "awq-quantization");
        home.write(
            ".claude/settings.json",
            r#"{ "skillOverrides": { "awq": "name-only" } }"#,
        );
        assert_eq!(
            failure(&home, false),
            json!({
                "kind": "set-in-claude-code",
                "skill": "awq-quantization",
                "listing": "nameOnly",
                "file": format!("~{sep}.claude{sep}settings.json"),
            })
        );

        // The organization's.
        let home = FakeHome::empty();
        skill(&home, "awq", "awq-quantization");
        home.write(
            "etc/claude-code/managed-settings.json",
            r#"{ "skillOverrides": { "awq": "off" } }"#,
        );
        assert_eq!(
            failure(&home, true),
            json!({
                "kind": "set-by-organization",
                "harness": "claude",
                "skill": "awq-quantization",
            })
        );
    }

    #[test]
    fn an_outside_edit_that_refuses_a_change_reaches_the_ui_naming_the_ai_tool() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let plan = iskillo
            .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
            .expect("plans");
        home.write(".claude/settings.json", "{ \"model\": \"sonnet\" }\n");
        let refused = iskillo.apply(&plan).expect_err("refused");

        let failure = TurnFailure::of(&plan, refused);

        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            serde_json::to_value(failure).unwrap(),
            json!({
                "kind": "changed-outside",
                "harness": "claude",
                "file": format!("~{sep}.claude{sep}settings.json"),
            })
        );
    }

    #[test]
    fn a_just_me_change_to_a_tracked_settings_file_reaches_the_ui_as_shared_through_git() {
        let home = FakeHome::machine();
        let dir = home.join("code/team-app");
        home.write("code/team-app/.claude/settings.local.json", "{}\n");
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &["commit", "-q", "-m", "first"],
        ] {
            let status = home.git(&dir, args).status().expect("git runs");
            assert!(status.success(), "git {args:?}");
        }
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let project = dir.display().to_string();
        let item = "csv-wrangler";

        let refused = turn_in(
            &iskillo,
            item,
            Harness::ClaudeCode,
            false,
            Some(&project),
            None,
        )
        .expect_err("refused");

        let sent = serde_json::to_value(refused).unwrap();
        assert_eq!(sent["kind"], "shared-through-git");
        assert!(
            sent["file"]
                .as_str()
                .unwrap()
                .ends_with("settings.local.json"),
            "{sent}"
        );
        // The UI's button asks again, Shared via git.
        let entry = turn_in(
            &iskillo,
            item,
            Harness::ClaudeCode,
            false,
            Some(&project),
            Some(Sharing::SharedViaGit),
        )
        .expect("saves shared via git");
        assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    }

    #[test]
    fn a_file_shared_through_git_since_planning_reaches_the_ui_as_shared_through_git() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let plan = iskillo
            .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
            .expect("plans");
        let file = "~/code/team-app/.claude/settings.local.json".to_owned();

        let failure = TurnFailure::of(&plan, WriteError::SharedThroughGit { file: file.clone() });

        assert_eq!(
            serde_json::to_value(failure).unwrap(),
            json!({ "kind": "shared-through-git", "file": file })
        );
    }

    #[test]
    fn a_codex_switch_writes_config_toml_and_reaches_the_ui_as_a_toml_file() {
        let home = FakeHome::builder().library().codex().build();
        let original = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let entry = turn(
            &iskillo,
            "npx-skills:acme-labs/agent-skills/release-notes",
            Harness::Codex,
            false,
        )
        .expect("turns off");
        let sent = serde_json::to_value(&entry).expect("serializes");

        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(sent["steps"][0]["harness"], "codex");
        assert_eq!(
            sent["files"][0]["file"]["shown"],
            format!("~{sep}.codex{sep}config.toml")
        );
        assert_eq!(sent["files"][0]["format"], "toml");
        assert_eq!(sent["files"][0]["backup"], "backups/1/0-config.toml.before");
        iskillo.undo(entry.id).expect("undoes");
        assert_eq!(
            std::fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
            original
        );
    }

    #[test]
    fn projects_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let sent = serde_json::to_value(iskillo.projects()).expect("serializes");

        let sep = std::path::MAIN_SEPARATOR;
        let shown = |rel: &str| format!("~{sep}{}", rel.replace('/', &sep.to_string()));
        assert_eq!(
            sent["projects"][1],
            json!({
                "name": "acme-web",
                "folder": { "path": home.join("code/acme-web"), "shown": shown("code/acme-web") },
                "foundIn": ["claude", "codex"],
                "lastUsed": 1_780_000_000_000_u64,
                "pinned": false,
                "worktrees": [{
                    "name": "fix-login",
                    "folder": {
                        "path": home.join("code/acme-web/.claude/worktrees/fix-login"),
                        "shown": shown("code/acme-web/.claude/worktrees/fix-login"),
                    },
                }],
            })
        );
        assert_eq!(sent["missing"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn an_opencode_project_change_reaches_the_ui_as_choose_shared_until_it_is_chosen() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let notes = home.join("code/notes-cli").display().to_string();
        let turn_off = |sharing| {
            turn_in(
                &iskillo,
                "chart-maker",
                Harness::OpenCode,
                false,
                Some(&notes),
                sharing,
            )
        };

        let refused = serde_json::to_value(turn_off(None).expect_err("refused")).unwrap();

        assert_eq!(refused["kind"], "choose-shared");
        assert_eq!(refused["harness"], "opencode");
        assert!(
            refused["file"]
                .as_str()
                .unwrap()
                .ends_with("opencode.jsonc")
        );
        let entry = turn_off(Some(Sharing::SharedViaGit)).expect("saves shared via git");
        assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    }

    #[test]
    fn use_everywhere_on_a_shared_file_reaches_the_ui_as_choose_shared_until_it_is_chosen() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let acme = home.join("code/acme-web").display().to_string();
        let reset = |sharing| {
            use_everywhere_in(
                &iskillo,
                "npx-skills:acme-labs/agent-skills/sql-formatter",
                Harness::ClaudeCode,
                &acme,
                sharing,
            )
        };

        let refused = serde_json::to_value(reset(None).expect_err("refused")).unwrap();

        assert_eq!(refused["kind"], "choose-shared");
        assert!(refused["file"].as_str().unwrap().ends_with("settings.json"));
        let entry = reset(Some(Sharing::SharedViaGit)).expect("drops the team's setting");
        assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    }

    #[test]
    fn a_skill_pinned_everywhere_reaches_a_projects_ui_in_the_shape_bridge_core_ts_expects() {
        // The shape app/ui/tests/support/projects.ts mirrors for the
        // "Pinned Everywhere" label (#82).
        let home = FakeHome::builder()
            .claude_code()
            .codex()
            .library()
            .projects()
            .build();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let plan = iskillo
            .plan_pin("release-notes", Harness::ClaudeCode)
            .expect("plans");
        iskillo.apply(&plan).expect("pins");
        let acme = home.join("code/acme-web").display().to_string();

        let sent = serde_json::to_value(inventory_in(&iskillo, Some(&acme))).expect("serializes");

        let items: Vec<&serde_json::Value> = sent["skills"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap())
            .collect();
        let item = |id: &str| *items.iter().find(|i| i["id"] == id).expect(id);
        let copy = &item("folder/release-notes")["harnesses"][0];
        assert_eq!(copy["harness"], "claude");
        assert_eq!(copy["placement"], "pinned");
        assert_eq!(copy["state"], "off");
        assert_eq!(copy["project"]["setHere"], "justMe");
        assert_eq!(copy["project"]["switch"]["kind"], "saves");
        let library = item("npx-skills:acme-labs/agent-skills/release-notes");
        assert_eq!(
            library["unseen"][0],
            json!({
                "harness": "claude",
                "reason": {
                    "kind": "pinned",
                    "copy": {
                        "path": home.join(".claude/skills/release-notes"),
                        "shown": format!("~{0}.claude{0}skills{0}release-notes", std::path::MAIN_SEPARATOR),
                    },
                },
            })
        );
        assert_eq!(copy.get("libraryGone"), None);

        // Once the library skill is uninstalled, the copy says so.
        let plan = iskillo
            .plan_uninstall("npx-skills:acme-labs/agent-skills/release-notes")
            .expect("plans");
        iskillo.uninstall(&plan).expect("uninstalls");
        let sent = serde_json::to_value(inventory_in(&iskillo, Some(&acme))).expect("serializes");
        let copy = sent["skills"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap())
            .find(|i| i["id"] == "folder/release-notes")
            .expect("the copy stays");
        assert_eq!(copy["harnesses"][0]["placement"], "pinned");
        assert_eq!(copy["harnesses"][0]["libraryGone"], true);
    }

    #[test]
    fn a_project_inventory_and_its_switches_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let acme = home.join("code/acme-web").display().to_string();

        let sent = serde_json::to_value(inventory_in(&iskillo, Some(&acme))).expect("serializes");

        assert_eq!(sent["scope"], json!({ "project": acme }));
        assert_eq!(sent["skills"][0]["source"], json!({ "kind": "project" }));
        let items: Vec<&serde_json::Value> = sent["skills"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap())
            .collect();
        let entry = |name: &str, harness: &str| {
            items
                .iter()
                .find(|i| i["name"] == name)
                .and_then(|i| {
                    i["harnesses"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|e| e["harness"] == harness)
                })
                .cloned()
                .unwrap_or_else(|| panic!("{name} in {harness}"))
        };
        assert_eq!(
            entry("release-notes", "claude")["project"],
            json!({
                "everywhere": "on",
                "setHere": "justMe",
                "switch": { "kind": "saves", "sharing": "justMe", "choices": ["justMe", "sharedViaGit"] },
            })
        );
        assert_eq!(
            entry("release-notes", "codex")["project"]["switch"],
            json!({ "kind": "notPossible", "reason": "codexSwitchesAreEverywhere" })
        );
        assert_eq!(
            entry("release-notes", "opencode")["project"]["switch"],
            json!({ "kind": "saves", "sharing": "sharedViaGit", "choices": ["sharedViaGit"] })
        );

        let changed = turn_in(
            &iskillo,
            "orchestra/csv-wrangler",
            Harness::ClaudeCode,
            false,
            Some(&acme),
            None,
        )
        .expect("turns off");
        let sent = serde_json::to_value(&changed).expect("serializes");
        assert_eq!(sent["steps"][0]["sharing"], "justMe");
        assert_eq!(
            sent["steps"][0]["project"]["path"],
            json!(home.join("code/acme-web"))
        );

        let reset = use_everywhere_in(
            &iskillo,
            "orchestra/csv-wrangler",
            Harness::ClaudeCode,
            &acme,
            None,
        )
        .expect("uses everywhere");
        let sent = serde_json::to_value(&reset).expect("serializes");
        assert_eq!(
            sent["steps"][0]["change"],
            json!({ "kind": "useEverywhere", "item": "csv-wrangler" })
        );
    }

    #[test]
    fn item_updates_reach_the_ui_in_the_shape_bridge_core_ts_expects() {
        use iskillo_core::stand_in::CannedSources;
        let home = FakeHome::machine();
        let tree = json!({
            "sha": "c".repeat(40),
            "truncated": false,
            "tree": [{ "path": "skills/release-notes", "type": "tree", "sha": "9".repeat(40) }],
        });
        // Every Skill's tree answers: a failed API request stops the rest.
        let sources = CannedSources::new()
            .answer(
                "https://api.github.com/repos/acme-labs/agent-skills/git/trees/HEAD?recursive=1",
                tree.to_string(),
            )
            .answer(
                "https://api.github.com/repos/jordan-example/deploy-skills/git/trees/HEAD?recursive=1",
                tree.to_string(),
            );
        let iskillo = Iskillo::new(Environment {
            sources: Box::new(sources),
            ..Environment::stand_in(home.path())
        })
        .expect("opens");
        iskillo.check_item_updates().expect("checks");

        let sent = serde_json::to_value(iskillo.item_updates()).expect("serializes");

        assert_eq!(sent["checkedAt"], iskillo_core::stand_in::NOW);
        let items = sent["items"].as_array().expect("a list");
        let release_notes = items
            .iter()
            .find(|u| u["item"]["name"] == "release-notes")
            .expect("release-notes");
        assert_eq!(
            release_notes["item"],
            json!({ "kind": "skill", "name": "release-notes", "repository": "acme-labs/agent-skills" })
        );
        assert_eq!(
            release_notes["state"],
            json!({ "state": "available", "latest": "9".repeat(40) })
        );
        assert_eq!(
            release_notes["link"],
            "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes"
        );
        assert_eq!(release_notes["foundAt"], iskillo_core::stand_in::NOW);
        assert_eq!(
            release_notes["itemIds"],
            json!(["npx-skills:acme-labs/agent-skills/release-notes"])
        );
        let commit_helper = items
            .iter()
            .find(|u| u["item"] == json!({ "kind": "plugin", "key": "commit-helper@acme-tools" }))
            .expect("commit-helper");
        // Offline for the marketplace: unknown, with the reason the UI counts.
        assert_eq!(
            commit_helper["state"],
            json!({ "state": "unknown", "reason": "unreachable" })
        );

        let detail = item_detail_in(
            &iskillo,
            "npx-skills:acme-labs/agent-skills/release-notes",
            None,
        )
        .expect("found");
        assert_eq!(
            serde_json::to_value(&detail).expect("serializes")["update"],
            json!({
                "kind": "available",
                "version": null,
                "link": "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes",
            })
        );
    }

    #[test]
    fn an_items_detail_reaches_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = FakeHome::empty();
        home.write(
            ".orchestra/skills/01-data-tools/chart-maker/SKILL.md",
            "---\nname: chart-maker\ndescription: Turn a table into a chart.\n---\n",
        );
        home.link_dir(
            ".claude/skills/chart-maker",
            iskillo_testkit::LinkTarget::InHome(".orchestra/skills/01-data-tools/chart-maker"),
        );
        home.write(".codex/config.toml", "");
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        let detail = item_detail_in(&iskillo, "orchestra/chart-maker", None).expect("found");
        let sent = serde_json::to_value(&detail).expect("serializes");

        let sep = std::path::MAIN_SEPARATOR;
        let shown = |rel: &str| format!("~{sep}{}", rel.replace('/', &sep.to_string()));
        assert_eq!(sent["item"]["id"], "orchestra/chart-maker");
        assert_eq!(sent["source"], json!({ "kind": "orchestra" }));
        assert_eq!(sent["groupId"], "orchestra");
        assert_eq!(sent["version"], json!(null));
        assert_eq!(sent["update"], json!(null));
        assert_eq!(
            sent["managedElsewhere"],
            json!({ "kind": "installer", "installer": "orchestra" })
        );
        assert_eq!(sent["harnesses"], json!(["claude", "codex"]));
        assert_eq!(
            sent["compatibility"],
            json!([
                { "harness": "claude", "compatibility": { "level": "works" } },
                { "harness": "codex", "compatibility": { "level": "unsupported", "reason": { "kind": "orchestraFolder" } } },
            ])
        );
        assert_eq!(
            sent["reach"],
            json!([
                { "harness": "claude", "reach": {
                    "kind": "linked",
                    "through": [{ "path": home.join(".claude/skills/chart-maker"), "shown": shown(".claude/skills/chart-maker") }],
                    "folder": {
                        "path": home.join(".orchestra/skills/01-data-tools/chart-maker"),
                        "shown": shown(".orchestra/skills/01-data-tools/chart-maker"),
                    },
                } },
                { "harness": "codex", "reach": { "kind": "unseen", "reason": { "kind": "orchestraFolder" } } },
            ])
        );
        assert_eq!(
            sent["rows"],
            json!([{
                "place": { "kind": "everywhere" },
                "cells": [
                    { "harness": "claude", "entry": sent["item"]["harnesses"][0], "unseen": null },
                    { "harness": "codex", "entry": null, "unseen": { "kind": "orchestraFolder" } },
                ],
            }])
        );

        let missing = item_detail_in(&iskillo, "orchestra/gone", None).expect_err("not found");
        assert_eq!(
            serde_json::to_value(missing).unwrap(),
            json!({ "kind": "not-found" })
        );
    }

    #[test]
    fn nothing_the_ui_is_sent_quotes_a_broken_settings_file() {
        use crate::broken_settings::{assert_clean, home, projects};
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

        assert_clean(
            "detect_tools",
            &detect_in(Environment::stand_in(home.path())),
        );
        assert_clean("list_projects", &iskillo.projects());
        assert_clean("get_settings", &settings_of(&iskillo));
        for project in projects(&home) {
            let project = project.as_deref();
            let inventory = inventory_in(&iskillo, project);
            assert_clean("list_inventory", &inventory);
            for item in inventory.all_skills() {
                assert_clean("item_detail", &item_detail_in(&iskillo, &item.id, project));
                for entry in &item.harnesses {
                    let on = entry.state != iskillo_core::inventory::State::On;
                    for sharing in [None, Some(Sharing::JustMe), Some(Sharing::SharedViaGit)] {
                        let turned =
                            turn_in(&iskillo, &item.id, entry.harness, on, project, sharing);
                        assert_clean("set_skill_state", &turned);
                    }
                    if let Some(project) = project {
                        for sharing in [None, Some(Sharing::SharedViaGit)] {
                            let used = use_everywhere_in(
                                &iskillo,
                                &item.id,
                                entry.harness,
                                project,
                                sharing,
                            );
                            assert_clean("use_everywhere", &used);
                        }
                    }
                }
            }
        }
        let activity = iskillo.activity().map_err(|e| e.to_string());
        assert_clean("list_activity", &activity);
        for entry in activity.unwrap_or_default() {
            assert_clean(
                "undo_activity",
                &iskillo.undo(entry.id).map_err(|e| e.to_string()),
            );
        }
    }
}
