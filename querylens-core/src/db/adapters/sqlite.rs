// SQLite adapter — handles local SQLite file database connections.
// Uses sqlx with the sqlite feature for async access.

use async_trait::async_trait;
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions, SqliteRow};
use sqlx::{Column, Row, TypeInfo};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct SqliteAdapter {
    pool: Arc<RwLock<Option<SqlitePool>>>,
}

impl SqliteAdapter {
    pub fn new() -> Self {
        Self {
            pool: Arc::new(RwLock::new(None)),
        }
    }
}

fn sqlite_cell_value(row: &SqliteRow, idx: usize) -> CellValue {
    let col = row.column(idx);
    let type_name = col.type_info().name();

    match type_name {
        "BOOLEAN" => row
            .try_get::<Option<bool>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bool)
            .unwrap_or(CellValue::Null),
        "INTEGER" => row
            .try_get::<Option<i64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int64)
            .unwrap_or(CellValue::Null),
        "REAL" => row
            .try_get::<Option<f64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Float64)
            .unwrap_or(CellValue::Null),
        "BLOB" => row
            .try_get::<Option<Vec<u8>>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bytes)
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
impl DatabaseAdapter for SqliteAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        // For SQLite, "database" is the file path. "host" is ignored.
        let path = config
            .database
            .as_deref()
            .ok_or(QueryLensError::ConfigError("SQLite requires a file path in the database field".into()))?;

        let url = format!("sqlite:{}", path);

        let pool = SqlitePoolOptions::new()
            .max_connections(1) // SQLite is single-writer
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

    async fn list_structures(&self, _parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let rows = sqlx::query(
            "SELECT name, type FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .fetch_all(pool)
        .await?;

        Ok(rows
            .iter()
            .map(|r| {
                let name: String = r.get("name");
                let obj_type: String = r.get("type");
                if obj_type == "view" {
                    StructureNode::View { name }
                } else {
                    StructureNode::Table { name, row_count_estimate: None }
                }
            })
            .collect())
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let start = std::time::Instant::now();
        let trimmed = query.trim().trim_end_matches(';');
        let first_word = trimmed.split_whitespace().next().unwrap_or("").to_uppercase();
        let is_select = first_word == "SELECT" || first_word == "WITH" || first_word == "VALUES"
            || first_word == "EXPLAIN" || first_word == "PRAGMA";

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
            "SELECT * FROM ({}) LIMIT {} OFFSET {}",
            trimmed,
            options.batch_size,
            options.offset
        );

        let rows: Vec<SqliteRow> = sqlx::query(&wrapped).fetch_all(pool).await?;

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
            .map(|row| (0..row.columns().len()).map(|i| sqlite_cell_value(row, i)).collect())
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
        Err(QueryLensError::QueryFailed(
            "SQLite does not support query cancellation".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let row = sqlx::query("SELECT sqlite_version()").fetch_one(pool).await?;
        let version: String = row.get(0);
        Ok(format!("SQLite {}", version))
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
