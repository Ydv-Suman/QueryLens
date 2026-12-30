// Cassandra/ScyllaDB adapter — connects via CQL using the scylla async driver.
// Supports CQL queries, keyspace/table browsing, and version introspection.

use async_trait::async_trait;
use scylla::frame::response::result::CqlValue;
use scylla::SessionBuilder;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct CassandraAdapter {
    session: Arc<RwLock<Option<scylla::Session>>>,
}

impl CassandraAdapter {
    pub fn new() -> Self {
        Self {
            session: Arc::new(RwLock::new(None)),
        }
    }

    async fn get_session(&self) -> Result<Arc<RwLock<Option<scylla::Session>>>> {
        let guard = self.session.read().await;
        if guard.is_none() {
            return Err(QueryLensError::ConnectionFailed("Not connected".into()));
        }
        drop(guard);
        Ok(Arc::clone(&self.session))
    }
}

/// Convert a CqlValue to our CellValue.
fn cql_to_cell(val: &CqlValue) -> CellValue {
    match val {
        CqlValue::Ascii(s) | CqlValue::Text(s) => CellValue::Text(s.clone()),
        CqlValue::Boolean(b) => CellValue::Bool(*b),
        CqlValue::SmallInt(i) => CellValue::Int16(*i),
        CqlValue::Int(i) => CellValue::Int32(*i),
        CqlValue::BigInt(i) => CellValue::Int64(*i),
        CqlValue::Counter(c) => CellValue::Int64(c.0),
        CqlValue::Float(f) => CellValue::Float32(*f),
        CqlValue::Double(f) => CellValue::Float64(*f),
        CqlValue::Blob(bytes) => CellValue::Bytes(bytes.clone()),
        CqlValue::Uuid(u) => CellValue::Uuid(u.to_string()),
        CqlValue::Timeuuid(t) => CellValue::Uuid(t.to_string()),
        CqlValue::Inet(addr) => CellValue::Text(addr.to_string()),
        CqlValue::TinyInt(i) => CellValue::Int32(*i as i32),
        CqlValue::Empty => CellValue::Null,
        // Everything else: format as debug string
        other => CellValue::Text(format!("{:?}", other)),
    }
}

#[async_trait]
impl DatabaseAdapter for CassandraAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(9042);
        let node = format!("{}:{}", host, port);

        let mut builder = SessionBuilder::new().known_node(&node);
        if let (Some(user), Some(pass)) = (&config.username, &config.password) {
            builder = builder.user(user, pass);
        }

        let session = builder.build().await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        if let Some(ref ks) = config.database {
            session.use_keyspace(ks, false).await
                .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;
        }

        *self.session.write().await = Some(session);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        self.session.write().await.take();
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let lock = match self.get_session().await {
            Ok(s) => s,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };
        let guard = lock.read().await;
        let session = guard.as_ref().unwrap();

        match session.query_unpaged("SELECT now() FROM system.local", &[]).await {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let lock = self.get_session().await?;
        let guard = lock.read().await;
        let session = guard.as_ref().unwrap();

        match parent {
            None => {
                let result = session
                    .query_unpaged("SELECT keyspace_name FROM system_schema.keyspaces", &[])
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                let legacy = result.into_legacy_result()
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                let mut nodes: Vec<StructureNode> = legacy.rows_or_empty()
                    .into_iter()
                    .filter_map(|row| {
                        let name = row.columns.first()?.as_ref()?.as_text()?.to_string();
                        Some(StructureNode::KeySpace { name })
                    })
                    .collect();
                nodes.sort_by(|a, b| {
                    let na = match a { StructureNode::KeySpace { name } => name.as_str(), _ => "" };
                    let nb = match b { StructureNode::KeySpace { name } => name.as_str(), _ => "" };
                    na.cmp(nb)
                });
                Ok(nodes)
            }
            Some(keyspace) => {
                let result = session
                    .query_unpaged(
                        "SELECT table_name FROM system_schema.tables WHERE keyspace_name = ?",
                        (keyspace.to_string(),),
                    )
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                let legacy = result.into_legacy_result()
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                let mut nodes: Vec<StructureNode> = legacy.rows_or_empty()
                    .into_iter()
                    .filter_map(|row| {
                        let name = row.columns.first()?.as_ref()?.as_text()?.to_string();
                        Some(StructureNode::Table { name, row_count_estimate: None })
                    })
                    .collect();
                nodes.sort_by(|a, b| {
                    let na = match a { StructureNode::Table { name, .. } => name.as_str(), _ => "" };
                    let nb = match b { StructureNode::Table { name, .. } => name.as_str(), _ => "" };
                    na.cmp(nb)
                });
                Ok(nodes)
            }
        }
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let lock = self.get_session().await?;
        let guard = lock.read().await;
        let session = guard.as_ref().unwrap();

        let start = std::time::Instant::now();
        let trimmed = query.trim().trim_end_matches(';');

        let result = session
            .query_unpaged(trimmed, &[])
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let legacy = result.into_legacy_result()
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        // If no rows (DDL/DML), return empty result
        let col_specs = legacy.col_specs();
        if col_specs.is_empty() {
            return Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        let columns: Vec<ColumnInfo> = col_specs
            .iter()
            .map(|spec| ColumnInfo {
                name: spec.name().to_string(),
                data_type: format!("{:?}", spec.typ()),
                nullable: true,
            })
            .collect();

        let all_rows = legacy.rows_or_empty();
        let result_rows: Vec<Vec<CellValue>> = all_rows
            .into_iter()
            .skip(options.offset)
            .take(options.batch_size)
            .map(|row| {
                row.columns
                    .iter()
                    .map(|opt| opt.as_ref().map(cql_to_cell).unwrap_or(CellValue::Null))
                    .collect()
            })
            .collect();

        let row_count = result_rows.len();

        Ok(QueryResult {
            columns,
            rows: result_rows,
            row_count,
            has_more: row_count == options.batch_size,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed("Cassandra does not support query cancellation".into()))
    }

    async fn server_version(&self) -> Result<String> {
        let lock = self.get_session().await?;
        let guard = lock.read().await;
        let session = guard.as_ref().unwrap();

        let result = session
            .query_unpaged("SELECT release_version FROM system.local", &[])
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let legacy = result.into_legacy_result()
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = legacy.rows_or_empty()
            .into_iter()
            .next()
            .and_then(|row| row.columns.into_iter().next()?.map(|v| format!("{:?}", v)))
            .unwrap_or_else(|| "unknown".to_string());

        Ok(format!("Cassandra {}", version))
    }

    fn supports_cancellation(&self) -> bool { false }
    fn supports_read_only(&self) -> bool { false }
}
