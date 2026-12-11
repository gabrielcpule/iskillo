//! The iskillo desktop app. Tauri commands live in [`commands`]; each is a
//! thin wrapper over `iskillo-core`'s facade, with no domain logic here.
//! [`checks`] keeps the Safety Checks the app has run; [`explain`] runs
//! Explain this on them; [`install`] installs from them; [`updates`] runs the launch-time update checks (iskillo's own, and Item Updates);
//! [`watch`] notices outside edits and tells the UI; [`bulk`] turns many Skills
//! on or off as one change; [`history`] is Settings' Clear history;
//! [`shown`] keeps the plans the UI was shown, which the webview gets
//! without any file's text (#79).

use std::sync::Mutex;
use tauri::{Emitter, Manager};

#[cfg(test)]
mod broken_settings;
pub mod bulk;
pub mod bundles;
pub mod checks;
pub mod commands;
pub mod explain;
pub mod history;
pub mod install;
pub mod make_available;
pub mod mcp;
pub mod pin;
pub mod plugins;
pub mod setup;
pub mod shown;
pub mod uninstall;
pub mod updates;
pub mod watch;

/// The file watcher, while the app runs (see [`watch`]).
#[derive(Default)]
struct Watcher(Mutex<Option<watch::Watching>>);

/// Starts the app window, the update check in the background, and the file
/// watcher that tells the UI when the setup changed outside iskillo. The
/// watcher stops when the app exits.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::AppState::for_this_machine())
        .manage(Watcher::default())
        .setup(|app| {
            let state = app.state::<commands::AppState>();
            let (iskillo, updates) = (state.iskillo(), state.updates());
            if let Some(iskillo) = &iskillo {
                let handle = app.handle().clone();
                let notify = move || {
                    let _ = handle.emit(watch::SETUP_CHANGED, ());
                };
                // Every Project's own settings and Skills folders too, so an
                // outside edit there refreshes a Project's view.
                let mut paths = iskillo.watched_paths();
                for project in iskillo.projects().projects {
                    paths.extend(iskillo.watched_paths_in(&project.folder.path));
                }
                // A write to `~/.claude.json` counts only when it changed
                // what iskillo reads there (#98).
                let reader = iskillo.clone();
                let digest = move |path: &std::path::Path| reader.watched_digest(path);
                // Without a watcher the app still works; it just doesn't
                // refresh on its own.
                if let Ok(watching) =
                    watch::Watching::start_comparing(paths, watch::QUIET, digest, notify)
                {
                    *lock(&app.state::<Watcher>().0) = Some(watching);
                }
            }
            let feed = updates::GitHubReleases::new(app.handle().clone());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                updates.check_on_launch(iskillo.as_deref(), &feed);
                // Item Updates after the app's own check, in the same
                // background task: the UI never waits for either.
                if let Some(iskillo) = &iskillo
                    && updates::check_items_on_launch(iskillo).is_some()
                {
                    let _ = handle.emit(updates::ITEM_UPDATES_CHANGED, ());
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::core_version,
            commands::check_source,
            commands::search,
            commands::read_checked_file,
            commands::detect_tools,
            commands::list_inventory,
            commands::explain_harness,
            commands::explain_check,
            commands::set_skill_state,
            bulk::plan_skills_state,
            bulk::set_skills_state,
            mcp::set_mcp_state,
            commands::list_activity,
            commands::undo_activity,
            history::plan_clear_history,
            history::clear_history,
            commands::use_everywhere,
            commands::item_detail,
            commands::list_projects,
            commands::add_project,
            commands::pin_project,
            commands::get_settings,
            commands::save_settings,
            commands::update_status,
            commands::item_updates,
            commands::check_item_updates,
            commands::plan_install,
            commands::install,
            commands::plan_uninstall,
            commands::uninstall,
            make_available::make_available,
            pin::pin_skill,
            pin::unpin_skill,
            pin::forget_pin,
            pin::remove_pinned_copy,
            plugins::list_plugins,
            plugins::set_plugin_state,
            bundles::list_bundles,
            setup::check_setup,
            setup::fix_setup_finding,
            setup::first_launch,
            setup::close_walkthrough,
        ])
        .build(tauri::generate_context!())
        .expect("iskillo couldn't start its window");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event
            && let Some(watching) = lock(&app.state::<Watcher>().0).take()
        {
            watching.stop();
        }
    });
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
