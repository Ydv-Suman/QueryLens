// Redis adapter — handles connections to Redis key-value stores.
// Parses text commands (GET, SET, KEYS, HGETALL, etc.) and returns results as tabular data.

use async_trait::async_trait;
use redis::aio::ConnectionManager;
use redis::{Client, Value};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct RedisAdapter {
    conn: Arc<RwLock<Option<ConnectionManager>>>,
}

impl RedisAdapter {
    pub fn new() -> Self {
        Self {
            conn: Arc::new(RwLock::new(None)),
        }
    }

    /// Build a Redis connection URL from config.
    fn build_url(config: &ConnectionConfig) -> String {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(6379);

        let scheme = if config.use_tls { "rediss" } else { "redis" };
        let auth = match (&config.username, &config.password) {
            (Some(user), Some(pass)) => format!("{}:{}@", super::encode_component(user), super::encode_component(pass)),
            (None, Some(pass)) => format!(":{}@", super::encode_component(pass)),
            _ => String::new(),
        };

        let db = config.database.as_deref().unwrap_or("0");

        format!("{scheme}://{auth}{host}:{port}/{db}")
    }
}

/// Convert a Redis `Value` into rows with appropriate columns.
/// Returns (columns, rows).
fn value_to_result(val: Value) -> (Vec<ColumnInfo>, Vec<Vec<CellValue>>) {
    match val {
        Value::Nil => (
            vec![col("value")],
            vec![vec![CellValue::Null]],
        ),
        Value::Int(i) => (
            vec![col("value")],
            vec![vec![CellValue::Int64(i)]],
        ),
        Value::BulkString(bytes) => (
            vec![col("value")],
            vec![vec![bytes_to_cell(bytes)]],
        ),
        Value::Okay => (
            vec![col("value")],
            vec![vec![CellValue::Text("OK".to_string())]],
        ),
        Value::SimpleString(s) | Value::VerbatimString { text: s, .. } => (
            vec![col("value")],
            vec![vec![CellValue::Text(s)]],
        ),
        Value::Array(items) => array_to_result(items),
        Value::Map(pairs) => {
            let cols = vec![col("field"), col("value")];
            let rows: Vec<Vec<CellValue>> = pairs
                .into_iter()
                .map(|(k, v)| vec![value_to_cell(k), value_to_cell(v)])
                .collect();
            if rows.is_empty() {
                (cols, vec![])
            } else {
                (cols, rows)
            }
        }
        Value::Double(f) => (
            vec![col("value")],
            vec![vec![CellValue::Float64(f)]],
        ),
        Value::Boolean(b) => (
            vec![col("value")],
            vec![vec![CellValue::Bool(b)]],
        ),
        Value::BigNumber(s) => (
            vec![col("value")],
            vec![vec![CellValue::Text(s.to_string())]],
        ),
        // Set type behaves like array
        Value::Set(items) => array_to_result(items),
        // Attribute wraps an inner value — just unwrap it
        Value::Attribute { data, .. } => value_to_result(*data),
        // Push messages — treat like array
        Value::Push { data, .. } => array_to_result(data),
        Value::ServerError(e) => (
            vec![col("error")],
            vec![vec![CellValue::Text(format!("{:?}", e))]],
        ),
        #[allow(unreachable_patterns)]
        other => (
            vec![col("value")],
            vec![vec![CellValue::Text(format!("{:?}", other))]],
        ),
    }
}

fn array_to_result(items: Vec<Value>) -> (Vec<ColumnInfo>, Vec<Vec<CellValue>>) {
    if items.is_empty() {
        return (vec![col("value")], vec![]);
    }

    // Check if this looks like a hash (alternating field/value from HGETALL).
    // Redis returns hash data as [field1, val1, field2, val2, ...] in RESP2 arrays.
    let looks_like_hash = items.len() >= 2
        && items.len() % 2 == 0
        && items.iter().step_by(2).all(|v| matches!(v, Value::BulkString(_)));

    if looks_like_hash {
        let cols = vec![col("field"), col("value")];
        let rows: Vec<Vec<CellValue>> = items
            .chunks(2)
            .map(|pair| vec![value_to_cell(pair[0].clone()), value_to_cell(pair[1].clone())])
            .collect();
        (cols, rows)
    } else {
        // Treat as a list of keys/values, one per row.
        let cols = vec![col("key")];
        let rows: Vec<Vec<CellValue>> = items
            .into_iter()
            .map(|v| vec![value_to_cell(v)])
            .collect();
        (cols, rows)
    }
}

fn value_to_cell(val: Value) -> CellValue {
    match val {
        Value::Nil => CellValue::Null,
        Value::Int(i) => CellValue::Int64(i),
        Value::BulkString(bytes) => bytes_to_cell(bytes),
        Value::SimpleString(s) | Value::VerbatimString { text: s, .. } => CellValue::Text(s),
        Value::Okay => CellValue::Text("OK".to_string()),
        Value::Double(f) => CellValue::Float64(f),
        Value::Boolean(b) => CellValue::Bool(b),
        Value::BigNumber(s) => CellValue::Text(s.to_string()),
        Value::Array(items) | Value::Set(items) | Value::Push { data: items, .. } => {
            let cells: Vec<CellValue> = items.into_iter().map(value_to_cell).collect();
            CellValue::Array(cells)
        }
        Value::Map(pairs) => {
            let obj: serde_json::Map<String, serde_json::Value> = pairs
                .into_iter()
                .map(|(k, v)| (cell_to_string(&value_to_cell(k)), cell_to_json(value_to_cell(v))))
                .collect();
            CellValue::Json(serde_json::Value::Object(obj))
        }
        Value::Attribute { data, .. } => value_to_cell(*data),
        Value::ServerError(e) => CellValue::Text(format!("ERR: {:?}", e)),
        #[allow(unreachable_patterns)]
        other => CellValue::Text(format!("{:?}", other)),
    }
}

fn bytes_to_cell(bytes: Vec<u8>) -> CellValue {
    match String::from_utf8(bytes) {
        Ok(s) => CellValue::Text(s),
        Err(e) => CellValue::Bytes(e.into_bytes()),
    }
}

fn cell_to_string(cell: &CellValue) -> String {
    match cell {
        CellValue::Text(s) => s.clone(),
        CellValue::Int64(i) => i.to_string(),
        CellValue::Null => "null".to_string(),
        _ => format!("{:?}", cell),
    }
}

fn cell_to_json(cell: CellValue) -> serde_json::Value {
    match cell {
        CellValue::Text(s) => serde_json::Value::String(s),
        CellValue::Int64(i) => serde_json::json!(i),
        CellValue::Float64(f) => serde_json::json!(f),
        CellValue::Bool(b) => serde_json::Value::Bool(b),
        CellValue::Null => serde_json::Value::Null,
        _ => serde_json::Value::String(cell_to_string(&cell)),
    }
}

fn col(name: &str) -> ColumnInfo {
    ColumnInfo {
        name: name.to_string(),
        data_type: "string".to_string(),
        nullable: true,
    }
}

#[async_trait]
impl DatabaseAdapter for RedisAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let url = Self::build_url(config);

        let client = Client::open(url)
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        let manager = ConnectionManager::new(client)
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        *self.conn.write().await = Some(manager);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        self.conn.write().await.take();
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let guard = self.conn.read().await;
        let mut conn = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?
            .clone();

        match redis::cmd("PING").query_async::<String>(&mut conn).await {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, _parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let guard = self.conn.read().await;
        let mut conn = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?
            .clone();

        let dbsize: i64 = redis::cmd("DBSIZE")
            .query_async(&mut conn)
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        Ok(vec![StructureNode::Database {
            name: format!("db (keys: {})", dbsize),
        }])
    }

    async fn execute_query(&self, query: &str, _options: &QueryOptions) -> Result<QueryResult> {
        let guard = self.conn.read().await;
        let mut conn = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?
            .clone();

        let start = std::time::Instant::now();
        let trimmed = query.trim();

        if trimmed.is_empty() {
            return Err(QueryLensError::QueryFailed("Empty command".into()));
        }

        // Parse command: split by whitespace, respecting double-quoted strings.
        let parts = parse_command(trimmed);
        if parts.is_empty() {
            return Err(QueryLensError::QueryFailed("Empty command".into()));
        }

        let mut cmd = redis::cmd(&parts[0].to_uppercase());
        for arg in &parts[1..] {
            cmd.arg(arg.as_str());
        }

        let val: Value = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let (columns, rows) = value_to_result(val);
        let row_count = rows.len();

        Ok(QueryResult {
            columns,
            rows,
            row_count,
            has_more: false,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed(
            "Redis does not support query cancellation".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let guard = self.conn.read().await;
        let mut conn = guard
            .as_ref()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))?
            .clone();

        let info: String = redis::cmd("INFO")
            .arg("server")
            .query_async(&mut conn)
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = info
            .lines()
            .find(|line| line.starts_with("redis_version:"))
            .and_then(|line| line.strip_prefix("redis_version:"))
            .map(|v| v.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        Ok(format!("Redis {}", version))
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}

/// Parse a Redis command string, splitting on whitespace but respecting double quotes.
fn parse_command(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' if !in_quotes => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }

    parts
}
