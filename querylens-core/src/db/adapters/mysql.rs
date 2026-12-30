// MySQL adapter — handles MySQL and MariaDB connections.
// Uses sqlx with the mysql feature for async pooled connections.

use async_trait::async_trait;
use sqlx::mysql::{MySqlPool, MySqlPoolOptions, MySqlRow};
use sqlx::{Column, Row, TypeInfo};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct MysqlAdapter {
    pool: Arc<RwLock<Option<MySqlPool>>>,
}

impl MysqlAdapter {
    pub fn new() -> Self {
        Self {
            pool: Arc::new(RwLock::new(None)),
        }
    }

    fn build_connection_string(config: &ConnectionConfig) -> String {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(3306);
        let user = config.username.as_deref().unwrap_or("root");
        let db = config.database.as_deref().unwrap_or("mysql");

        let tls = if config.use_tls { "?ssl-mode=required" } else { "" };
        let user = super::encode_component(user);
        let db = super::encode_component(db);
        match &config.password {
            Some(pw) => format!("mysql://{user}:{}@{host}:{port}/{db}{tls}", super::encode_component(pw)),
            None => format!("mysql://{user}@{host}:{port}/{db}{tls}"),
        }
    }
}

fn mysql_cell_value(row: &MySqlRow, idx: usize) -> CellValue {
    let col = row.column(idx);
    let type_name = col.type_info().name();

    match type_name {
        "BOOLEAN" | "TINYINT(1)" => row
            .try_get::<Option<bool>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bool)
            .unwrap_or(CellValue::Null),
        "SMALLINT" | "TINYINT" => row
            .try_get::<Option<i16>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int16)
            .unwrap_or(CellValue::Null),
        "INT" | "MEDIUMINT" => row
            .try_get::<Option<i32>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int32)
            .unwrap_or(CellValue::Null),
        "BIGINT" => row
            .try_get::<Option<i64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int64)
            .unwrap_or(CellValue::Null),
        "FLOAT" => row
            .try_get::<Option<f32>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Float32)
            .unwrap_or(CellValue::Null),
        "DOUBLE" => row
            .try_get::<Option<f64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Float64)
            .unwrap_or(CellValue::Null),
        "DECIMAL" | "NUMERIC" => row
            .try_get::<Option<String>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Decimal)
            .unwrap_or(CellValue::Null),
        "JSON" => row
            .try_get::<Option<serde_json::Value>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Json)
            .unwrap_or(CellValue::Null),
        "BLOB" | "BINARY" | "VARBINARY" | "LONGBLOB" | "MEDIUMBLOB" | "TINYBLOB" => row
            .try_get::<Option<Vec<u8>>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bytes)
            .unwrap_or(CellValue::Null),
        "DATETIME" | "TIMESTAMP" => row
            .try_get::<Option<chrono::NaiveDateTime>, _>(idx)
            .ok()
            .flatten()
            .map(|v| CellValue::Timestamp(v.to_string()))
            .unwrap_or(CellValue::Null),
        "DATE" => row
            .try_get::<Option<chrono::NaiveDate>, _>(idx)
            .ok()
            .flatten()
            .map(|v| CellValue::Date(v.to_string()))
            .unwrap_or(CellValue::Null),
        "TIME" => row
            .try_get::<Option<chrono::NaiveTime>, _>(idx)
            .ok()
            .flatten()
            .map(|v| CellValue::Time(v.to_string()))
            .unwrap_or(CellValue::Null),
        _ => row
            .try_get::<Option<String>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Text)
            .unwrap_or(CellValue::Null),
    }
}

#[async_trait]
impl DatabaseAdapter for MysqlAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let url = Self::build_connection_string(config);
        let pool = MySqlPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_millis(config.timeout_ms))
            .connect(&url)
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        *self.pool.write().await = Some(pool);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        if let Some(pool) = self.pool.write().await.take() {
            pool.close().await;
        }
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        match sqlx::query("SELECT 1").execute(pool).await {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        match parent {
            None => {
                let rows = sqlx::query("SHOW DATABASES")
                    .fetch_all(pool)
                    .await?;
                Ok(rows
                    .iter()
                    .map(|r| StructureNode::Database {
                        name: r.get(0),
                    })
                    .collect())
            }
            Some(db) => {
                let rows = sqlx::query(&format!(
                    "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = '{}'",
                    db.replace('\'', "''")
                ))
                .fetch_all(pool)
                .await?;

                Ok(rows
                    .iter()
                    .map(|r| {
                        let name: String = r.get("TABLE_NAME");
                        let table_type: String = r.get("TABLE_TYPE");
                        if table_type == "VIEW" {
                            StructureNode::View { name }
                        } else {
                            StructureNode::Table { name, row_count_estimate: None }
                        }
                    })
                    .collect())
            }
        }
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let start = std::time::Instant::now();
        let trimmed = query.trim().trim_end_matches(';');
        let first_word = trimmed.split_whitespace().next().unwrap_or("").to_uppercase();
        let is_select = first_word == "SELECT" || first_word == "WITH" || first_word == "TABLE"
            || first_word == "VALUES" || first_word == "SHOW" || first_word == "EXPLAIN"
            || first_word == "DESCRIBE" || first_word == "DESC";

        if !is_select {
            let result = sqlx::query(trimmed).execute(pool).await?;
            return Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: Some(result.rows_affected()),
            });
        }

        let wrapped = format!(
            "SELECT * FROM ({}) AS _ql LIMIT {} OFFSET {}",
            trimmed,
            options.batch_size,
            options.offset
        );

        let rows: Vec<MySqlRow> = sqlx::query(&wrapped).fetch_all(pool).await?;

        let columns: Vec<ColumnInfo> = if rows.is_empty() {
            Vec::new()
        } else {
            rows[0]
                .columns()
                .iter()
                .map(|c| ColumnInfo {
                    name: c.name().to_string(),
                    data_type: c.type_info().name().to_string(),
                    nullable: true,
                })
                .collect()
        };

        let result_rows: Vec<Vec<CellValue>> = rows
            .iter()
            .map(|row| (0..row.columns().len()).map(|i| mysql_cell_value(row, i)).collect())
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
        // MySQL supports KILL QUERY but needs the connection thread ID
        Err(QueryLensError::QueryFailed(
            "Query cancellation requires thread ID tracking — not yet implemented".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let row = sqlx::query("SELECT VERSION()").fetch_one(pool).await?;
        let version: String = row.get(0);
        Ok(version)
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        true
    }
}
