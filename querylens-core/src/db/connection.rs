// Connection manager — holds active database connections, handles lifecycle and pooling.
// Each connection gets a UUID and is tracked in a concurrent map.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::{ConnectionStatus, DatabaseType, QueryResult, StructureNode};
use crate::db::adapters;
use crate::error::{QueryLensError, Result};

/// A tracked connection with its adapter and metadata.
pub struct ActiveConnection {
    pub id: Uuid,
    pub name: String,
    pub db_type: DatabaseType,
    pub adapter: Box<dyn DatabaseAdapter>,
    pub status: ConnectionStatus,
    pub read_only: bool,
}

/// Manages all active database connections in the workspace.
pub struct ConnectionManager {
    connections: Arc<RwLock<HashMap<Uuid, ActiveConnection>>>,
}

impl ConnectionManager {
    pub fn new() -> Self {
        Self {
            connections: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Open a new connection and return its ID.
    pub async fn connect(
        &self,
        name: String,
        db_type: DatabaseType,
        config: ConnectionConfig,
    ) -> Result<Uuid> {
        let mut adapter = adapters::create_adapter(&db_type)?;
        adapter.connect(&config).await?;
        // Some adapters defer authentication until the first command.
        match adapter.test_connection().await {
            Ok(ConnectionStatus::Connected) => {}
            status => {
                let _ = adapter.disconnect().await;
                return Err(match status {
                    Err(err) => err,
                    Ok(ConnectionStatus::Error(message)) => QueryLensError::ConnectionFailed(message),
                    _ => QueryLensError::ConnectionFailed("Connection test failed".into()),
                });
            }
        }

        let id = Uuid::new_v4();
        let conn = ActiveConnection {
            id,
            name,
            db_type,
            adapter,
            status: ConnectionStatus::Connected,
            read_only: config.read_only,
        };

        self.connections.write().await.insert(id, conn);
        Ok(id)
    }

    /// Disconnect and remove a connection.
    pub async fn disconnect(&self, id: &Uuid) -> Result<()> {
        let mut connections = self.connections.write().await;
        if let Some(mut conn) = connections.remove(id) {
            conn.adapter.disconnect().await?;
            Ok(())
        } else {
            Err(QueryLensError::ConnectionFailed(format!(
                "Connection {} not found", id
            )))
        }
    }

    /// Run a sync operation on a connection's metadata.
    pub async fn with_connection<T>(&self, id: &Uuid, f: impl FnOnce(&ActiveConnection) -> T) -> Result<T> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        Ok(f(conn))
    }

    /// Test connection health.
    pub async fn test(&self, id: &Uuid) -> Result<ConnectionStatus> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        conn.adapter.test_connection().await
    }

    /// Get server version.
    pub async fn server_version(&self, id: &Uuid) -> Result<String> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        conn.adapter.server_version().await
    }

    /// Execute a query on a connection.
    pub async fn execute_query(&self, id: &Uuid, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        conn.adapter.execute_query(query, options).await
    }

    /// Cancel a running query.
    pub async fn cancel_query(&self, id: &Uuid) -> Result<()> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        conn.adapter.cancel_query().await
    }

    /// List database structures.
    pub async fn list_structures(&self, id: &Uuid, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let connections = self.connections.read().await;
        let conn = connections.get(id)
            .ok_or_else(|| QueryLensError::ConnectionFailed(format!("Connection {} not found", id)))?;
        conn.adapter.list_structures(parent).await
    }

    /// List all active connections with their status.
    pub async fn list_connections(&self) -> Vec<ConnectionInfo> {
        let connections = self.connections.read().await;
        connections
            .values()
            .map(|c| ConnectionInfo {
                id: c.id,
                name: c.name.clone(),
                db_type: c.db_type.clone(),
                status: c.status.clone(),
                read_only: c.read_only,
            })
            .collect()
    }

    /// Disconnect all connections (app shutdown).
    #[allow(dead_code)]
    pub async fn disconnect_all(&self) {
        let mut connections = self.connections.write().await;
        for (_, mut conn) in connections.drain() {
            let _ = conn.adapter.disconnect().await;
        }
    }
}

/// Serializable connection info for the frontend.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ConnectionInfo {
    pub id: Uuid,
    pub name: String,
    pub db_type: DatabaseType,
    pub status: ConnectionStatus,
    pub read_only: bool,
}
