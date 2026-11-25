//! The iskillo desktop app. Tauri commands live in [`commands`]; each is a
//! thin wrapper over `iskillo-core`'s facade, with no domain logic here.

pub mod commands;

/// Starts the app window.
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::core_version,
            commands::detect_tools,
            commands::list_inventory
        ])
        .run(tauri::generate_context!())
        .expect("iskillo couldn't start its window");
}
