// Connection profile management commands — CRUD for saved connection profiles.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::db::types::DatabaseType;
use querylens_core::error::AppError;
use querylens_core::state::app_state::AppState;
use querylens_core::state::keychain;
use querylens_core::state::models::ConnectionProfile;

#[tauri::command]
pub async fn save_connection_profile(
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
    id: Option<String>,
) -> Result<String, AppError> {
    let profile_id = match id {
        Some(existing) => Uuid::parse_str(&existing).map_err(|e| AppError {
            code: "INVALID_ID".into(),
            message: e.to_string(),
        })?,
        None => Uuid::new_v4(),
    };

    let now = chrono::Utc::now().to_rfc3339();

    let profile = ConnectionProfile {
        id: profile_id,
        name,
        db_type,
        host,
        port,
        username,
        database,
        use_tls,
        read_only,
        timeout_ms: 10_000,
        options: std::collections::HashMap::new(),
        created_at: now.clone(),
        updated_at: now,
    };

    app_state.save_profile(&profile).await.map_err(AppError::from)?;

    // Store password in OS keychain if provided
    if let Some(pw) = password {
        if !pw.is_empty() {
            keychain::store_password(&profile_id, &pw).map_err(AppError::from)?;
        }
    }

    Ok(profile_id.to_string())
}

#[tauri::command]
pub async fn get_connection_profiles(
    app_state: State<'_, Arc<AppState>>,
) -> Result<Vec<ConnectionProfile>, AppError> {
    app_state.get_profiles().await.map_err(AppError::from)
}

#[tauri::command]
pub async fn delete_connection_profile(
    app_state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), AppError> {
    let profile_id = Uuid::parse_str(&id).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })?;

    app_state.delete_profile(&profile_id).await.map_err(AppError::from)?;
    let _ = keychain::delete_password(&profile_id);
    Ok(())
}
