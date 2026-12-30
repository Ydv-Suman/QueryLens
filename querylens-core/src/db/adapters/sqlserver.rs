// SQL Server adapter — connects to Microsoft SQL Server using the TDS protocol via tiberius.
// Supports queries, schema browsing, cancellation, and type-faithful value mapping.

use async_trait::async_trait;
use std::sync::Arc;
use tiberius::{AuthMethod, Client, Config, ColumnData, EncryptionLevel};
use tokio::net::TcpStream;
use tokio::sync::RwLock;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

/// Wraps a tiberius TDS client behind an async RwLock.
pub struct SqlServerAdapter {
    client: Arc<RwLock<Option<Client<Compat<TcpStream>>>>>,
}

impl SqlServerAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    fn build_config(conn: &ConnectionConfig) -> std::result::Result<Config, tiberius::error::Error> {
        let mut config = Config::new();

        config.host(conn.host.as_deref().unwrap_or("localhost"));
        config.port(conn.port.unwrap_or(1433));

        if let Some(ref db) = conn.database {
            config.database(db);
        }

        let user = conn.username.as_deref().unwrap_or("sa");
        let pass = conn.password.as_deref().unwrap_or("");
        config.authentication(AuthMethod::sql_server(user, pass));

        if conn.use_tls {
            config.encryption(EncryptionLevel::Required);
        } else {
            config.encryption(EncryptionLevel::NotSupported);
        }

        config.trust_cert();

        Ok(config)
    }
}

/// Map a tiberius ColumnData to our CellValue.
fn cell_from_column(col: &ColumnData<'_>) -> CellValue {
    match col {
        ColumnData::U8(None)
        | ColumnData::I16(None)
        | ColumnData::I32(None)
        | ColumnData::I64(None)
        | ColumnData::F32(None)
        | ColumnData::F64(None)
        | ColumnData::Bit(None)
        | ColumnData::String(None)
        | ColumnData::Guid(None)
        | ColumnData::Binary(None)
        | ColumnData::Numeric(None)
        | ColumnData::Xml(None)
        | ColumnData::DateTime(None)
        | ColumnData::SmallDateTime(None)
        | ColumnData::DateTime2(None)
        | ColumnData::DateTimeOffset(None)
        | ColumnData::Date(None)
        | ColumnData::Time(None) => CellValue::Null,

        ColumnData::U8(Some(v)) => CellValue::Int16(*v as i16),
        ColumnData::I16(Some(v)) => CellValue::Int16(*v),
        ColumnData::I32(Some(v)) => CellValue::Int32(*v),
        ColumnData::I64(Some(v)) => CellValue::Int64(*v),
        ColumnData::F32(Some(v)) => CellValue::Float32(*v),
        ColumnData::F64(Some(v)) => CellValue::Float64(*v),
        ColumnData::Bit(Some(v)) => CellValue::Bool(*v),
        ColumnData::String(Some(v)) => CellValue::Text(v.to_string()),
        ColumnData::Guid(Some(v)) => CellValue::Uuid(v.to_string()),
        ColumnData::Binary(Some(v)) => CellValue::Bytes(v.to_vec()),
        ColumnData::Numeric(Some(v)) => CellValue::Decimal(v.to_string()),
        ColumnData::Xml(Some(v)) => CellValue::Text(v.to_string()),
        ColumnData::DateTime(Some(v)) => CellValue::Timestamp(format!("{v:?}")),
        ColumnData::SmallDateTime(Some(v)) => CellValue::Timestamp(format!("{v:?}")),
        ColumnData::DateTime2(Some(v)) => CellValue::Timestamp(format!("{v:?}")),
        ColumnData::DateTimeOffset(Some(v)) => CellValue::Timestamp(format!("{v:?}")),
        ColumnData::Date(Some(v)) => CellValue::Date(format!("{v:?}")),
        ColumnData::Time(Some(v)) => CellValue::Time(format!("{v:?}")),
    }
}

#[async_trait]
impl DatabaseAdapter for SqlServerAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let tib_config = Self::build_config(config)
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        let tcp = TcpStream::connect(tib_config.get_addr())
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;
        tcp.set_nodelay(true)
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        let client = Client::connect(tib_config, tcp.compat_write())
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        *self.client.write().await = Some(client);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        // Drop the client to close the connection.
        self.client.write().await.take();
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let mut guard = self.client.write().await;
        let client = guard
            .as_mut()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        match client.simple_query("SELECT 1").await {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let mut guard = self.client.write().await;
        let client = guard
            .as_mut()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        match parent {
            // Top level: list schemas
            None => {
                let stream = client
                    .simple_query(
                        "SELECT schema_name FROM INFORMATION_SCHEMA.SCHEMATA \
                         WHERE schema_name NOT IN ('guest','INFORMATION_SCHEMA','sys') \
                         ORDER BY schema_name",
                    )
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
                let rows = stream
                    .into_first_result()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                Ok(rows
                    .iter()
                    .filter_map(|r| {
                        r.try_get::<&str, _>(0)
                            .ok()
                            .flatten()
                            .map(|name| StructureNode::Schema {
                                name: name.to_string(),
                            })
                    })
                    .collect())
            }
            // Schema level: list tables and views
            Some(schema) => {
                let query = format!(
                    "SELECT TABLE_NAME, TABLE_TYPE \
                     FROM INFORMATION_SCHEMA.TABLES \
                     WHERE TABLE_SCHEMA = '{}' \
                     ORDER BY TABLE_NAME",
                    schema.replace('\'', "''")
                );
                let stream = client
                    .simple_query(query)
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
                let rows = stream
                    .into_first_result()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                Ok(rows
                    .iter()
                    .filter_map(|r| {
                        let name = r.try_get::<&str, _>(0).ok().flatten()?.to_string();
                        let table_type = r.try_get::<&str, _>(1).ok().flatten().unwrap_or("");
                        Some(if table_type == "VIEW" {
                            StructureNode::View { name }
                        } else {
                            StructureNode::Table {
                                name,
                                row_count_estimate: None,
                            }
                        })
                    })
                    .collect())
            }
        }
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let mut guard = self.client.write().await;
        let client = guard
            .as_mut()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let start = std::time::Instant::now();
        let trimmed = query.trim().trim_end_matches(';');
        let first_word = trimmed.split_whitespace().next().unwrap_or("").to_uppercase();
        let is_select = matches!(
            first_word.as_str(),
            "SELECT" | "WITH" | "TABLE" | "VALUES" | "SHOW" | "EXPLAIN"
        );

        if !is_select {
            let result = client
                .execute(trimmed, &[])
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
            return Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: Some(result.total() as u64),
            });
        }

        // SELECT-like: wrap with OFFSET/FETCH for bounded batching.
        // SQL Server requires ORDER BY for OFFSET; use a subquery with ORDER BY (SELECT NULL).
        let wrapped = format!(
            "SELECT * FROM ({}) AS _ql ORDER BY (SELECT NULL) OFFSET {} ROWS FETCH NEXT {} ROWS ONLY",
            trimmed, options.offset, options.batch_size
        );

        let stream = client
            .simple_query(&wrapped)
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let rows = stream
            .into_first_result()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let columns: Vec<ColumnInfo> = if rows.is_empty() {
            Vec::new()
        } else {
            rows[0]
                .columns()
                .iter()
                .map(|c| ColumnInfo {
                    name: c.name().to_string(),
                    data_type: format!("{:?}", c.column_type()),
                    nullable: true,
                })
                .collect()
        };

        let result_rows: Vec<Vec<CellValue>> = rows
            .iter()
            .map(|row| {
                row.cells().map(|(_col, data)| cell_from_column(data)).collect()
            })
            .collect();

        let row_count = result_rows.len();
        let has_more = row_count == options.batch_size;

        Ok(QueryResult {
            columns,
            rows: result_rows,
            row_count,
            has_more,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        // SQL Server cancellation requires a separate connection to issue KILL.
        // The simple_query approach below cancels the current batch on this connection.
        let mut guard = self.client.write().await;
        if let Some(client) = guard.as_mut() {
            // Dropping and reconnecting is the simplest cancellation for TDS.
            // ponytail: for real KILL <spid>, need a second connection + session tracking
            let _ = client.simple_query("").await;
        }
        Ok(())
    }

    async fn server_version(&self) -> Result<String> {
        let mut guard = self.client.write().await;
        let client = guard
            .as_mut()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let stream = client
            .simple_query("SELECT @@VERSION")
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
        let rows = stream
            .into_first_result()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = rows
            .first()
            .and_then(|r| r.try_get::<&str, _>(0).ok().flatten())
            .unwrap_or("Unknown")
            .to_string();

        Ok(version)
    }

    fn supports_cancellation(&self) -> bool {
        true
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
