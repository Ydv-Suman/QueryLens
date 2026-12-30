// DatabaseAdapter trait — the core abstraction every database driver implements.
// Each adapter handles connection, querying, structure browsing, and cancellation.

use async_trait::async_trait;
use crate::db::types::{ConnectionStatus, QueryResult, StructureNode};
use crate::error::Result;

/// Configuration for connecting to any database.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ConnectionConfig {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub username: Option<String>,
    /// Password is never stored here — fetched from OS keychain at connect time.
    #[serde(skip)]
    pub password: Option<String>,
    pub database: Option<String>,
    pub use_tls: bool,
    pub read_only: bool,
    pub timeout_ms: u64,
    /// Database-specific extra options (e.g., authSource for Mongo, keyspace for Cassandra).
    pub options: std::collections::HashMap<String, String>,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            host: Some("localhost".to_string()),
            port: None,
            username: None,
            password: None,
            database: None,
            use_tls: false,
            read_only: false,
            timeout_ms: 10_000,
            options: std::collections::HashMap::new(),
        }
    }
}

/// Query execution options.
#[derive(Debug, Clone)]
pub struct QueryOptions {
    pub batch_size: usize,
    pub offset: usize,
    #[allow(dead_code)]
    pub timeout_ms: Option<u64>,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self {
            batch_size: 500,
            offset: 0,
            timeout_ms: None,
        }
    }
}

#[async_trait]
#[allow(dead_code)]
pub trait DatabaseAdapter: Send + Sync {
    /// Open connection to the database.
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()>;

    /// Close the connection.
    async fn disconnect(&mut self) -> Result<()>;

    /// Test if connection is alive.
    async fn test_connection(&self) -> Result<ConnectionStatus>;

    /// Get top-level structure nodes (databases, schemas, keyspaces, etc.).
    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>>;

    /// Execute a query and return a bounded batch of results.
    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult>;

    /// Cancel a running query if the database supports it.
    async fn cancel_query(&self) -> Result<()>;

    /// Get server version info.
    async fn server_version(&self) -> Result<String>;

    /// Whether this adapter supports query cancellation.
    fn supports_cancellation(&self) -> bool;

    /// Whether this adapter supports read-only mode.
    fn supports_read_only(&self) -> bool;
}
