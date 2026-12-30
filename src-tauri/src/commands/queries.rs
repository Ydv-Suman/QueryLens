// Query execution commands — run queries, cancel, browse database structures.
// Automatically records query history on each execution.

use tauri::State;
use uuid::Uuid;
use std::sync::Arc;

use querylens_core::db::adapter::QueryOptions;
use querylens_core::db::connection::ConnectionManager;
use querylens_core::db::types::{QueryResult, StructureNode};
use querylens_core::error::AppError;
use querylens_core::state::app_state::AppState;
use querylens_core::state::models::QueryHistoryEntry;

/// Max query length: 1 MB. Trust-boundary check since input comes from the frontend.
const MAX_QUERY_BYTES: usize = 1_048_576;

/// Write keywords that are rejected on read-only connections (case-insensitive first word).
const WRITE_KEYWORDS: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE",
    "TRUNCATE", "GRANT", "REVOKE", "MERGE",
];

fn parse_uuid(s: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(s).map_err(|e| AppError {
        code: "INVALID_ID".into(),
        message: e.to_string(),
    })
}

/// Strip leading SQL comments (-- and /* */) and whitespace to find the first keyword.
fn strip_leading_comments(sql: &str) -> &str {
    let mut s = sql.trim_start();
    loop {
        if s.starts_with("--") {
            // Skip to end of line
            s = s.find('\n').map_or("", |i| &s[i + 1..]).trim_start();
        } else if s.starts_with("/*") {
            // Skip to closing */
            s = s.find("*/").map_or("", |i| &s[i + 2..]).trim_start();
        } else {
            return s;
        }
    }
}

/// Extract the first word (keyword) from a query after stripping comments.
fn first_keyword(sql: &str) -> &str {
    let s = strip_leading_comments(sql);
    s.split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
}

fn validate_query(query: &str) -> Result<(), AppError> {
    if query.trim().is_empty() {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Query is empty.".into(),
        });
    }
    if query.len() > MAX_QUERY_BYTES {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("Query exceeds maximum length of {} bytes.", MAX_QUERY_BYTES),
        });
    }
    Ok(())
}

fn enforce_read_only(query: &str) -> Result<(), AppError> {
    let kw = first_keyword(query).to_uppercase();
    if WRITE_KEYWORDS.iter().any(|w| kw == *w) {
        return Err(AppError {
            code: "READ_ONLY".into(),
            message: "Connection is read-only. Write operations are not allowed.".into(),
        });
    }
    Ok(())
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
    // Trust-boundary validation
    validate_query(&query)?;

    let id = parse_uuid(&connection_id)?;
    let options = QueryOptions {
        batch_size: batch_size.unwrap_or(500),
        offset: offset.unwrap_or(0),
        timeout_ms: None,
    };

    // Check read-only flag and get connection name
    let (conn_name, is_read_only) = manager
        .with_connection(&id, |c| (c.name.clone(), c.read_only))
        .await
        .map_err(AppError::from)?;

    if is_read_only {
        enforce_read_only(&query)?;
    }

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
