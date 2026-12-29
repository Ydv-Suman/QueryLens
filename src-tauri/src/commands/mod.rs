// Tauri IPC commands — the bridge between frontend and Rust backend.
// Each command maps to a frontend invocable function.

pub mod connections;
pub mod queries;
pub mod profiles;
pub mod history;
pub mod export;
pub mod structure;
