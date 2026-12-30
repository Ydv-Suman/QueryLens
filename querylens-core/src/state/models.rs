// Data models for connection profiles, saved queries, and query history.
// Stored in local SQLite — never sent to external services.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::db::types::DatabaseType;

/// A saved connection profile. Password stored in OS keychain, not here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionProfile {
    pub id: Uuid,
    pub name: String,
    pub db_type: DatabaseType,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub username: Option<String>,
    pub database: Option<String>,
    pub use_tls: bool,
    pub read_only: bool,
    pub timeout_ms: u64,
    pub options: std::collections::HashMap<String, String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A saved query tied to a connection profile or global.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQuery {
    pub id: Uuid,
    pub name: String,
    pub query: String,
    pub connection_id: Option<Uuid>,
    pub created_at: String,
    pub updated_at: String,
}

/// A query execution history entry. Sensitive data (passwords) never stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryHistoryEntry {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub connection_name: String,
    pub query: String,
    pub execution_time_ms: u64,
    pub row_count: Option<usize>,
    pub error: Option<String>,
    pub executed_at: String,
}
