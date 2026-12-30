// PostgreSQL adapter — handles Postgres, CockroachDB, TimescaleDB, and pgvector connections.
// Uses sqlx for async, pooled connections with TLS support.

use async_trait::async_trait;
use sqlx::postgres::{PgPool, PgPoolOptions, PgRow};
use sqlx::{Column, Row, TypeInfo};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct PostgresAdapter {
    pool: Arc<RwLock<Option<PgPool>>>,
}

impl PostgresAdapter {
    pub fn new() -> Self {
        Self {
            pool: Arc::new(RwLock::new(None)),
        }
    }

    fn build_connection_string(config: &ConnectionConfig) -> String {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(5432);
        let user = config.username.as_deref().unwrap_or("postgres");
        let db = config.database.as_deref().unwrap_or("postgres");

        let mut url = format!("postgres://{}@{}:{}/{}", user, host, port, db);

        if let Some(ref pw) = config.password {
            url = format!(
                "postgres://{}:{}@{}:{}/{}",
                user,
                urlencoding(pw),
                host,
                port,
                db
            );
        }

        let ssl_mode = if config.use_tls { "require" } else { "prefer" };
        url.push_str(&format!("?sslmode={}", ssl_mode));

        url
    }
}

/// Minimal URL encoding for password special characters.
fn urlencoding(s: &str) -> String {
    s.replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace('@', "%40")
        .replace(':', "%3A")
        .replace('/', "%2F")
}

/// Convert a sqlx PgRow column value to our CellValue type.
fn pg_cell_value(row: &PgRow, idx: usize) -> CellValue {
    let col = row.column(idx);
    let type_name = col.type_info().name();

    // Try each type, fall back to text representation
    match type_name {
        "BOOL" => row
            .try_get::<Option<bool>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bool)
            .unwrap_or(CellValue::Null),
        "INT2" | "SMALLINT" | "SMALLSERIAL" => row
            .try_get::<Option<i16>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int16)
            .unwrap_or(CellValue::Null),
        "INT4" | "INT" | "INTEGER" | "SERIAL" => row
            .try_get::<Option<i32>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int32)
            .unwrap_or(CellValue::Null),
        "INT8" | "BIGINT" | "BIGSERIAL" => row
            .try_get::<Option<i64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Int64)
            .unwrap_or(CellValue::Null),
        "FLOAT4" | "REAL" => row
            .try_get::<Option<f32>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Float32)
            .unwrap_or(CellValue::Null),
        "FLOAT8" | "DOUBLE PRECISION" => row
            .try_get::<Option<f64>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Float64)
            .unwrap_or(CellValue::Null),
        "JSON" | "JSONB" => row
            .try_get::<Option<serde_json::Value>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Json)
            .unwrap_or(CellValue::Null),
        "UUID" => row
            .try_get::<Option<uuid::Uuid>, _>(idx)
            .ok()
            .flatten()
            .map(|v| CellValue::Uuid(v.to_string()))
            .unwrap_or(CellValue::Null),
        "BYTEA" => row
            .try_get::<Option<Vec<u8>>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Bytes)
            .unwrap_or(CellValue::Null),
        "TIMESTAMP" | "TIMESTAMPTZ" => row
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
        "TIME" | "TIMETZ" => row
            .try_get::<Option<chrono::NaiveTime>, _>(idx)
            .ok()
            .flatten()
            .map(|v| CellValue::Time(v.to_string()))
            .unwrap_or(CellValue::Null),
        // NUMERIC/DECIMAL — preserve as string to avoid precision loss
        "NUMERIC" | "DECIMAL" => row
            .try_get::<Option<String>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Decimal)
            .unwrap_or(CellValue::Null),
        // Default: try as string
        _ => row
            .try_get::<Option<String>, _>(idx)
            .ok()
            .flatten()
            .map(CellValue::Text)
            .unwrap_or(CellValue::Null),
    }
}

#[async_trait]
impl DatabaseAdapter for PostgresAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let url = Self::build_connection_string(config);
        let pool = PgPoolOptions::new()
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
            // Top level: list schemas
            None => {
                let rows = sqlx::query(
                    "SELECT schema_name FROM information_schema.schemata \
                     WHERE schema_name NOT IN ('pg_catalog', 'information_schema', 'pg_toast') \
                     ORDER BY schema_name",
                )
                .fetch_all(pool)
                .await?;

                Ok(rows
                    .iter()
                    .map(|r| StructureNode::Schema {
                        name: r.get("schema_name"),
                    })
                    .collect())
            }
            // Schema level: list tables and views
            Some(schema) => {
                let tables = sqlx::query(
                    "SELECT table_name, table_type \
                     FROM information_schema.tables \
                     WHERE table_schema = $1 \
                     ORDER BY table_name",
                )
                .bind(schema)
                .fetch_all(pool)
                .await?;

                Ok(tables
                    .iter()
                    .map(|r| {
                        let name: String = r.get("table_name");
                        let table_type: String = r.get("table_type");
                        if table_type == "VIEW" {
                            StructureNode::View { name }
                        } else {
                            StructureNode::Table {
                                name,
                                row_count_estimate: None,
                            }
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
            || first_word == "VALUES" || first_word == "SHOW" || first_word == "EXPLAIN";

        if !is_select {
            // DDL/DML: run directly, return affected rows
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

        // SELECT-like: wrap with LIMIT/OFFSET for bounded batching
        let wrapped = format!(
            "SELECT * FROM ({}) AS _ql LIMIT {} OFFSET {}",
            trimmed,
            options.batch_size,
            options.offset
        );

        let rows: Vec<PgRow> = sqlx::query(&wrapped).fetch_all(pool).await?;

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
            .map(|row| (0..row.columns().len()).map(|i| pg_cell_value(row, i)).collect())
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
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        sqlx::query("SELECT pg_cancel_backend(pg_backend_pid())")
            .execute(pool)
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
        Ok(())
    }

    async fn server_version(&self) -> Result<String> {
        let guard = self.pool.read().await;
        let pool = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?;

        let row = sqlx::query("SELECT version()")
            .fetch_one(pool)
            .await?;
        let version: String = row.get(0);
        Ok(version)
    }

    fn supports_cancellation(&self) -> bool {
        true
    }

    fn supports_read_only(&self) -> bool {
        true
    }
}
