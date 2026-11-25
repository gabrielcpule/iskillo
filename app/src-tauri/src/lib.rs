//! The iskillo desktop app. Tauri commands live in [`commands`]; each is a
//! thin wrapper over `iskillo-core`'s facade, with no domain logic here.
//! [`checks`] keeps the Safety Checks the app has run; [`explain`] runs
//! Explain this on them; [`updates`] runs the launch-time update check.

use tauri::Manager;

pub mod checks;
pub mod commands;
pub mod explain;
pub mod updates;

/// Starts the app window, and the update check in the background.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::AppState::for_this_machine())
        .setup(|app| {
            let state = app.state::<commands::AppState>();
            let (iskillo, updates) = (state.iskillo(), state.updates());
            let feed = updates::GitHubReleases::new(app.handle().clone());
            tauri::async_runtime::spawn_blocking(move || {
                updates.check_on_launch(iskillo.as_deref(), &feed);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::core_version,
            commands::check_source,
            commands::read_checked_file,
            commands::detect_tools,
            commands::list_inventory,
            commands::explain_harness,
            commands::explain_check,
            commands::set_skill_state,
            commands::list_activity,
            commands::undo_activity,
            commands::use_everywhere,
            commands::list_projects,
            commands::add_project,
            commands::pin_project,
            commands::get_settings,
            commands::save_settings,
            commands::update_status,
        ])
        .run(tauri::generate_context!())
        .expect("iskillo couldn't start its window");
}
