// Connection management commands — connect, disconnect, test, list active connections.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::db::connection::{ConnectionInfo, ConnectionManager};
use querylens_core::db::adapter::ConnectionConfig;
use querylens_core::db::types::DatabaseType;
use querylens_core::error::AppError;
use querylens_core::state::app_state::AppState;
use querylens_core::state::keychain;

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn connect_database(
    manager: State<'_, Arc<ConnectionManager>>,
    app_state: State<'_, Arc<AppState>>,
    name: String,
    db_type: DatabaseType,
    host: Option<String>,
    port: Option<u16>,
    username: Option<String>,
    password: Option<String>,
    database: Option<String>,
    use_tls: bool,
    read_only: bool,
    profile_id: Option<String>,
) -> Result<String, AppError> {
    let profile = if let Some(pid) = profile_id {
        let id = parse_uuid(&pid)?;
        let profiles = app_state.get_profiles().await.map_err(AppError::from)?;
        Some(profiles.into_iter().find(|p| p.id == id).ok_or_else(|| AppError {
            code: "INVALID_ID".into(),
            message: "Saved connection no longer exists.".into(),
        })?)
    } else {
        None
    };
    let resolved_password = match (password.filter(|p| !p.is_empty()), &profile) {
        (None, Some(saved)) if db_type != DatabaseType::Sqlite => {
            keychain::get_password(&saved.id).map_err(AppError::from)?
        }
        (password, _) => password,
    };

    let config = ConnectionConfig {
        host,
        port,
        username,
        password: resolved_password,
        database,
        use_tls,
        read_only,
        timeout_ms: profile.as_ref().map_or(10_000, |p| p.timeout_ms),
        options: profile.map(|p| p.options).unwrap_or_default(),
    };

    let id = manager.connect(name, db_type, config).await.map_err(AppError::from)?;
    Ok(id.to_string())
}

#[tauri::command]
pub async fn disconnect_database(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
) -> Result<(), AppError> {
    let id = parse_uuid(&connection_id)?;
    manager.disconnect(&id).await.map_err(AppError::from)
}

#[tauri::command]
pub async fn test_connection(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
) -> Result<String, AppError> {
    let id = parse_uuid(&connection_id)?;
    let status = manager.test(&id).await.map_err(AppError::from)?;
    serde_json::to_string(&status).map_err(|e| AppError {
        code: "SERIALIZATION_ERROR".into(),
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn list_connections(
    manager: State<'_, Arc<ConnectionManager>>,
) -> Result<Vec<ConnectionInfo>, AppError> {
    Ok(manager.list_connections().await)
}

#[tauri::command]
pub async fn get_server_version(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
) -> Result<String, AppError> {
    let id = parse_uuid(&connection_id)?;
    manager.server_version(&id).await.map_err(AppError::from)
}
