// Query history and saved query commands — manage execution history and bookmarked queries.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::error::AppError;
use querylens_core::state::app_state::AppState;
use querylens_core::state::models::{QueryHistoryEntry, SavedQuery};

#[tauri::command]
pub async fn get_query_history(
    app_state: State<'_, Arc<AppState>>,
    limit: Option<usize>,
) -> Result<Vec<QueryHistoryEntry>, AppError> {
    app_state.get_history(limit.unwrap_or(100)).await.map_err(AppError::from)
}

#[tauri::command]
pub async fn clear_query_history(
    app_state: State<'_, Arc<AppState>>,
) -> Result<(), AppError> {
    app_state.clear_history().await.map_err(AppError::from)
}

#[tauri::command]
pub async fn save_query(
    app_state: State<'_, Arc<AppState>>,
    name: String,
    query: String,
    connection_id: Option<String>,
) -> Result<String, AppError> {
    let conn_id = match connection_id {
        Some(id) => Some(Uuid::parse_str(&id).map_err(|e| AppError {
            code: "INVALID_ID".into(),
            message: e.to_string(),
        })?),
        None => None,
    };

    let now = chrono::Utc::now().to_rfc3339();
    let saved = SavedQuery {
        id: Uuid::new_v4(),
        name,
        query,
        connection_id: conn_id,
        created_at: now.clone(),
        updated_at: now,
    };

    app_state.save_query(&saved).await.map_err(AppError::from)?;
    Ok(saved.id.to_string())
}

#[tauri::command]
pub async fn get_saved_queries(
    app_state: State<'_, Arc<AppState>>,
    connection_id: Option<String>,
) -> Result<Vec<SavedQuery>, AppError> {
    let conn_id = match connection_id {
        Some(id) => Some(Uuid::parse_str(&id).map_err(|e| AppError {
            code: "INVALID_ID".into(),
            message: e.to_string(),
        })?),
        None => None,
    };

    app_state.get_saved_queries(conn_id.as_ref()).await.map_err(AppError::from)
}

#[tauri::command]
pub async fn delete_saved_query(
    app_state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), AppError> {
    let query_id = Uuid::parse_str(&id).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })?;
    app_state.delete_saved_query(&query_id).await.map_err(AppError::from)
}
