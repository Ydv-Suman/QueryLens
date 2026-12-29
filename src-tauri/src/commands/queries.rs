// Query execution commands — run queries, cancel, browse database structures.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use crate::db::adapter::QueryOptions;
use crate::db::connection::ConnectionManager;
use crate::db::types::{QueryResult, StructureNode};
use crate::error::AppError;

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn execute_query(
    manager: State<'_, Arc<ConnectionManager>>,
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

    manager.execute_query(&id, &query, &options).await.map_err(AppError::from)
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
