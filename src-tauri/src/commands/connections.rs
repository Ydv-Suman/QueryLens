// Connection management commands — connect, disconnect, test, list active connections.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::db::connection::{ConnectionInfo, ConnectionManager};
use querylens_core::db::adapter::ConnectionConfig;
use querylens_core::db::types::DatabaseType;
use querylens_core::error::AppError;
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
    let resolved_password = match (&password, &profile_id) {
        (None, Some(pid)) | (Some(_), Some(pid)) if password.as_deref().unwrap_or("").is_empty() => {
            let uid = parse_uuid(pid)?;
            match keychain::get_password(&uid) {
                Ok(pw) => pw,
                Err(e) => {
                    log::warn!("Keychain lookup failed for profile {}: {}", pid, e);
                    None
                }
            }
        }
        (Some(pw), _) => Some(pw.clone()),
        _ => None,
    };

    let config = ConnectionConfig {
        host,
        port,
        username,
        password: resolved_password,
        database,
        use_tls,
        read_only,
        timeout_ms: 10_000,
        options: std::collections::HashMap::new(),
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
