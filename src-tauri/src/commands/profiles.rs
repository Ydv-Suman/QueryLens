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
    let id_is_edit = id.is_some();
    let profile_id = match id {
        Some(existing) => Uuid::parse_str(&existing).map_err(|e| AppError {
            code: "INVALID_ID".into(),
            message: e.to_string(),
        })?,
        None => Uuid::new_v4(),
    };

    let existing = if id_is_edit {
        app_state.get_profiles().await.map_err(AppError::from)?.into_iter().find(|p| p.id == profile_id)
    } else { None };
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
        timeout_ms: existing.as_ref().map_or(10_000, |p| p.timeout_ms),
        options: existing.as_ref().map(|p| p.options.clone()).unwrap_or_default(),
        created_at: existing.map_or_else(|| now.clone(), |p| p.created_at),
        updated_at: now,
    };

    app_state.save_profile_with_password(&profile, password.as_deref()).await.map_err(AppError::from)?;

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
