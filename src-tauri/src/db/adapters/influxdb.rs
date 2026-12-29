// InfluxDB v2 adapter — connects via HTTP API using reqwest.
// Supports Flux queries, bucket browsing, and health/version introspection.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

/// Holds the HTTP client, base URL, and org name.
pub struct InfluxDbAdapter {
    client: Arc<RwLock<Option<(reqwest::Client, String, String)>>>,
}

impl InfluxDbAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    /// Build base URL from connection config.
    fn build_base_url(config: &ConnectionConfig) -> String {
        let scheme = if config.use_tls { "https" } else { "http" };
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(8086);
        format!("{}://{}:{}", scheme, host, port)
    }

    /// Get a reference to the connected client, base URL, and org, or error.
    async fn get_client(&self) -> Result<(reqwest::Client, String, String)> {
        let guard = self.client.read().await;
        guard
            .as_ref()
            .cloned()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))
    }
}

/// Parse InfluxDB CSV response into columns and rows.
/// InfluxDB returns annotated CSV with a header prefixed by metadata lines starting with '#'.
fn parse_csv_response(body: &str) -> (Vec<String>, Vec<Vec<CellValue>>) {
    let mut lines = body.lines().peekable();
    let mut col_names: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<CellValue>> = Vec::new();

    // Skip annotation lines (start with '#') and empty lines
    while let Some(line) = lines.peek() {
        if line.starts_with('#') || line.trim().is_empty() {
            lines.next();
        } else {
            break;
        }
    }

    // Next non-empty line is the header
    if let Some(header) = lines.next() {
        col_names = header.split(',').map(|s| s.trim().to_string()).collect();
    }

    // Remaining lines are data rows
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cells: Vec<CellValue> = trimmed
            .split(',')
            .map(|s| {
                let s = s.trim();
                if s.is_empty() {
                    CellValue::Null
                } else if let Ok(i) = s.parse::<i64>() {
                    CellValue::Int64(i)
                } else if let Ok(f) = s.parse::<f64>() {
                    CellValue::Float64(f)
                } else if s == "true" || s == "false" {
                    CellValue::Bool(s == "true")
                } else {
                    CellValue::Text(s.to_string())
                }
            })
            .collect();
        rows.push(cells);
    }

    // Filter out internal columns like "" (empty), "result", "table" if present
    // but keep all by default — user can see the full output
    (col_names, rows)
}

#[async_trait]
impl DatabaseAdapter for InfluxDbAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let base_url = Self::build_base_url(config);
        let org = config
            .options
            .get("org")
            .cloned()
            .or_else(|| config.database.clone())
            .unwrap_or_default();

        let mut client_builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(config.timeout_ms));

        if config.use_tls {
            if config.options.get("accept_invalid_certs") == Some(&"true".to_string()) {
                client_builder = client_builder.danger_accept_invalid_certs(true);
            }
        }

        // Set up auth: Bearer token from password, or basic auth
        if let Some(ref token) = config.password {
            client_builder = client_builder.default_headers({
                let mut headers = reqwest::header::HeaderMap::new();
                headers.insert(
                    reqwest::header::AUTHORIZATION,
                    reqwest::header::HeaderValue::from_str(&format!("Token {}", token))
                        .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?,
                );
                headers
            });
        }

        let client = client_builder
            .build()
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        // Verify connectivity via health endpoint
        let resp = client
            .get(format!("{}/health", base_url))
            .send()
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(QueryLensError::ConnectionFailed(format!(
                "InfluxDB returned {}",
                resp.status()
            )));
        }

        *self.client.write().await = Some((client, base_url, org));
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        *self.client.write().await = None;
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let (client, base_url, _org) = match self.get_client().await {
            Ok(c) => c,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };

        match client.get(format!("{}/health", base_url)).send().await {
            Ok(resp) if resp.status().is_success() => Ok(ConnectionStatus::Connected),
            Ok(resp) => Ok(ConnectionStatus::Error(format!("HTTP {}", resp.status()))),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, _parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let (client, base_url, org) = self.get_client().await?;

        let resp = client
            .get(format!("{}/api/v2/buckets", base_url))
            .query(&[("org", &org)])
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let status = resp.status();
        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if !status.is_success() {
            let msg = json["message"]
                .as_str()
                .unwrap_or("Failed to list buckets");
            return Err(QueryLensError::QueryFailed(msg.to_string()));
        }

        let mut nodes: Vec<StructureNode> = json["buckets"]
            .as_array()
            .map(|buckets| {
                buckets
                    .iter()
                    .filter_map(|b| {
                        let name = b["name"].as_str()?;
                        // Skip internal system buckets
                        if name.starts_with("_") {
                            return None;
                        }
                        Some(StructureNode::Bucket {
                            name: name.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        nodes.sort_by(|a, b| {
            let na = match a { StructureNode::Bucket { name } => name.as_str(), _ => "" };
            let nb = match b { StructureNode::Bucket { name } => name.as_str(), _ => "" };
            na.cmp(nb)
        });

        Ok(nodes)
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let (client, base_url, org) = self.get_client().await?;
        let start = std::time::Instant::now();
        let trimmed = query.trim();

        let resp = client
            .post(format!("{}/api/v2/query", base_url))
            .query(&[("org", &org)])
            .header("Content-Type", "application/vnd.flux")
            .header("Accept", "text/csv")
            .body(trimmed.to_string())
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if !status.is_success() {
            return Err(QueryLensError::QueryFailed(body));
        }

        let (col_names, all_rows) = parse_csv_response(&body);

        let columns: Vec<ColumnInfo> = col_names
            .iter()
            .map(|name| ColumnInfo {
                name: name.clone(),
                data_type: "dynamic".to_string(),
                nullable: true,
            })
            .collect();

        let paged_rows: Vec<Vec<CellValue>> = all_rows
            .into_iter()
            .skip(options.offset)
            .take(options.batch_size)
            .collect();

        let row_count = paged_rows.len();
        let has_more = row_count == options.batch_size;

        Ok(QueryResult {
            columns,
            rows: paged_rows,
            row_count,
            has_more,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed(
            "InfluxDB does not support query cancellation".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let (client, base_url, _org) = self.get_client().await?;

        let resp = client
            .get(format!("{}/health", base_url))
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = json["version"]
            .as_str()
            .unwrap_or("unknown");
        let status = json["status"]
            .as_str()
            .unwrap_or("unknown");

        Ok(format!("InfluxDB {} (status: {})", version, status))
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
