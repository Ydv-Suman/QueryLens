// QueryLens — fast, universal desktop database client.
// This is the Tauri application entry point that wires all modules together.

pub use querylens_core::{db, error, state};
mod commands;

use std::sync::Arc;
use tauri::Manager;
use db::connection::ConnectionManager;
use state::app_state::AppState;

use commands::connections::*;
use commands::queries::*;
use commands::profiles::*;
use commands::history::*;
use commands::export::*;
use commands::structure::*;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let manager = Arc::new(ConnectionManager::new());
            app.manage(manager);

            let data_dir = app.path().app_data_dir().expect("Failed to resolve app data directory");

            // Block on async init — only runs once at startup
            let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
            let app_state = rt.block_on(async {
                AppState::new(data_dir).await.expect("Failed to initialize local database")
            });
            app.manage(Arc::new(app_state));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            connect_database,
            disconnect_database,
            test_connection,
            list_connections,
            get_server_version,
            execute_query,
            cancel_query,
            list_structures,
            save_connection_profile,
            get_connection_profiles,
            delete_connection_profile,
            get_query_history,
            clear_query_history,
            save_query,
            get_saved_queries,
            delete_saved_query,
            // Export
            export_to_csv,
            export_to_json,
            // Structure inspection
            get_table_columns,
        ])
        .run(tauri::generate_context!())
        .expect("Failed to start QueryLens");
}
