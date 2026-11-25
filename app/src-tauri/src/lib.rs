//! The iskillo desktop app. Tauri commands live in [`commands`]; each is a
//! thin wrapper over `iskillo-core`'s facade, with no domain logic here.
//! [`checks`] keeps the Safety Checks the app has run; [`explain`] runs
//! Explain this on them.

pub mod checks;
pub mod commands;
pub mod explain;

/// Starts the app window.
pub fn run() {
    tauri::Builder::default()
        .manage(commands::AppState::for_this_machine())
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
        ])
        .run(tauri::generate_context!())
        .expect("iskillo couldn't start its window");
}
