// Query execution commands — run queries, cancel, browse database structures.
// Automatically records query history on each execution.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use crate::db::adapter::QueryOptions;
use crate::db::connection::ConnectionManager;
use crate::db::types::{QueryResult, StructureNode};
use crate::error::AppError;
use crate::state::app_state::AppState;
use crate::state::models::QueryHistoryEntry;

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn execute_query(
    manager: State<'_, Arc<ConnectionManager>>,
    app_state: State<'_, Arc<AppState>>,
    connection_id: String,
    query: String,
    batch_size: Option<usize>,
    offset: Option<usize>,
) -> Result<QueryResult, AppError> {
    let id = parse_uuid(&connection_id)?;
    let options = QueryOptions {
        batch_size: batch_size.unwrap_or(500),
        offset: offset.unwrap_or(0),
        timeout_ms: None,
    };

    // Get connection name for history
    let conn_name = manager.with_connection(&id, |c| c.name.clone()).await.unwrap_or_default();

    let result = manager.execute_query(&id, &query, &options).await;

    // Record in history (best effort — don't fail the query if history write fails)
    let history_entry = QueryHistoryEntry {
        id: Uuid::new_v4(),
        connection_id: id,
        connection_name: conn_name,
        query: query.clone(),
        execution_time_ms: result.as_ref().map(|r| r.execution_time_ms).unwrap_or(0),
        row_count: result.as_ref().ok().map(|r| r.row_count),
        error: result.as_ref().err().map(|e| e.to_string()),
        executed_at: chrono::Utc::now().to_rfc3339(),
    };
    let _ = app_state.add_history(&history_entry).await;

    result.map_err(AppError::from)
}

#[tauri::command]
pub async fn cancel_query(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
) -> Result<(), AppError> {
    let id = parse_uuid(&connection_id)?;
    manager.cancel_query(&id).await.map_err(AppError::from)
}

#[tauri::command]
pub async fn list_structures(
    manager: State<'_, Arc<ConnectionManager>>,
    connection_id: String,
    parent: Option<String>,
) -> Result<Vec<StructureNode>, AppError> {
    let id = parse_uuid(&connection_id)?;
    manager.list_structures(&id, parent.as_deref()).await.map_err(AppError::from)
}
