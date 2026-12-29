// ClickHouse adapter — connects via HTTP interface using reqwest.
// Supports SQL queries, database/table browsing, and version introspection.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct ClickHouseAdapter {
    client: Arc<RwLock<Option<ClickHouseConn>>>,
}

#[derive(Clone)]
struct ClickHouseConn {
    client: reqwest::Client,
    base_url: String,
    user: Option<String>,
    password: Option<String>,
}

impl ClickHouseConn {
    fn post_query(&self, sql: &str) -> reqwest::RequestBuilder {
        let mut req = self.client.post(&self.base_url);
        if let Some(ref u) = self.user {
            req = req.query(&[("user", u)]);
        }
        if let Some(ref p) = self.password {
            req = req.query(&[("password", p)]);
        }
        req.query(&[("query", &sql.to_string())])
    }

    async fn raw_query(&self, sql: &str, format: Option<&str>) -> Result<String> {
        let query_str = match format {
            Some(fmt) => format!("{} FORMAT {}", sql.trim().trim_end_matches(';'), fmt),
            None => sql.trim().trim_end_matches(';').to_string(),
        };

        let resp = self.post_query(&query_str)
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let status = resp.status();
        let body = resp.text().await.map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if !status.is_success() {
            return Err(QueryLensError::QueryFailed(body));
        }
        Ok(body)
    }
}

impl ClickHouseAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    fn build_base_url(config: &ConnectionConfig) -> String {
        let scheme = if config.use_tls { "https" } else { "http" };
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(8123);
        format!("{}://{}:{}", scheme, host, port)
    }

    async fn get_conn(&self) -> Result<ClickHouseConn> {
        let guard = self.client.read().await;
        guard.as_ref().cloned().ok_or(QueryLensError::ConnectionFailed("Not connected".into()))
    }
}

fn json_to_cell(val: &Value) -> CellValue {
    match val {
        Value::Null => CellValue::Null,
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() { CellValue::Int64(i) }
            else if let Some(f) = n.as_f64() { CellValue::Float64(f) }
            else { CellValue::Text(n.to_string()) }
        }
        Value::String(s) => CellValue::Text(s.clone()),
        Value::Array(_) | Value::Object(_) => CellValue::Json(val.clone()),
    }
}

#[async_trait]
impl DatabaseAdapter for ClickHouseAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let base_url = Self::build_base_url(config);

        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(config.timeout_ms));

        if config.use_tls {
            if config.options.get("accept_invalid_certs") == Some(&"true".to_string()) {
                builder = builder.danger_accept_invalid_certs(true);
            }
        }

        let client = builder.build().map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        // Verify connectivity
        let resp = client.get(format!("{}/ping", base_url)).send().await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(QueryLensError::ConnectionFailed(format!("ClickHouse returned {}", resp.status())));
        }

        *self.client.write().await = Some(ClickHouseConn {
            client,
            base_url,
            user: config.username.clone(),
            password: config.password.clone(),
        });
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        *self.client.write().await = None;
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let conn = match self.get_conn().await {
            Ok(c) => c,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };
        match conn.client.get(format!("{}/ping", conn.base_url)).send().await {
            Ok(resp) if resp.status().is_success() => Ok(ConnectionStatus::Connected),
            Ok(resp) => Ok(ConnectionStatus::Error(format!("HTTP {}", resp.status()))),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let conn = self.get_conn().await?;

        match parent {
            None => {
                let body = conn.raw_query("SHOW DATABASES", Some("JSONEachRow")).await?;
                let mut nodes: Vec<StructureNode> = body.lines()
                    .filter(|l| !l.trim().is_empty())
                    .filter_map(|l| {
                        let val: Value = serde_json::from_str(l).ok()?;
                        let name = val["name"].as_str()?.to_string();
                        Some(StructureNode::Database { name })
                    })
                    .collect();
                nodes.sort_by(|a, b| {
                    let na = match a { StructureNode::Database { name } => name.as_str(), _ => "" };
                    let nb = match b { StructureNode::Database { name } => name.as_str(), _ => "" };
                    na.cmp(nb)
                });
                Ok(nodes)
            }
            Some(db_name) => {
                let body = conn.raw_query(&format!("SHOW TABLES FROM {}", db_name), Some("JSONEachRow")).await?;
                let mut nodes: Vec<StructureNode> = body.lines()
                    .filter(|l| !l.trim().is_empty())
                    .filter_map(|l| {
                        let val: Value = serde_json::from_str(l).ok()?;
                        let name = val["name"].as_str()?.to_string();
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
        let conn = self.get_conn().await?;
        let start = std::time::Instant::now();
        let trimmed = query.trim().trim_end_matches(';');

        let first_word = trimmed.split_whitespace().next().unwrap_or("").to_uppercase();
        let is_select = matches!(first_word.as_str(), "SELECT" | "WITH" | "SHOW" | "DESCRIBE" | "EXPLAIN");

        if !is_select {
            conn.raw_query(trimmed, None).await?;
            return Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        let wrapped = format!("SELECT * FROM ({}) AS _ql LIMIT {} OFFSET {}", trimmed, options.batch_size, options.offset);
        let body = conn.raw_query(&wrapped, Some("JSONEachRow")).await?;

        let rows_json: Vec<Value> = body.lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();

        if rows_json.is_empty() {
            return Ok(QueryResult {
                columns: Vec::new(), rows: Vec::new(), row_count: 0, has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64, affected_rows: None,
            });
        }

        let col_names: Vec<String> = rows_json[0].as_object()
            .map(|obj| obj.keys().cloned().collect()).unwrap_or_default();

        let columns: Vec<ColumnInfo> = col_names.iter().map(|name| ColumnInfo {
            name: name.clone(), data_type: "dynamic".to_string(), nullable: true,
        }).collect();

        let rows: Vec<Vec<CellValue>> = rows_json.iter().map(|obj| {
            col_names.iter().map(|col| obj.get(col).map(json_to_cell).unwrap_or(CellValue::Null)).collect()
        }).collect();

        let row_count = rows.len();
        Ok(QueryResult {
            columns, rows, row_count, has_more: row_count == options.batch_size,
            execution_time_ms: start.elapsed().as_millis() as u64, affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed("ClickHouse does not support query cancellation via this adapter".into()))
    }

    async fn server_version(&self) -> Result<String> {
        let conn = self.get_conn().await?;
        let body = conn.raw_query("SELECT version()", None).await?;
        Ok(format!("ClickHouse {}", body.trim()))
    }

    fn supports_cancellation(&self) -> bool { false }
    fn supports_read_only(&self) -> bool { false }
}
