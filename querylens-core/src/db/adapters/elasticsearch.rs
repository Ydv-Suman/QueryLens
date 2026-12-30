// Elasticsearch adapter — connects via REST API using reqwest.
// Supports SQL queries (POST /_sql) and raw REST requests (GET/POST/PUT/DELETE path body).

use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct ElasticsearchAdapter {
    client: Arc<RwLock<Option<(reqwest::Client, String)>>>,
}

impl ElasticsearchAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    /// Build base URL from connection config.
    fn build_base_url(config: &ConnectionConfig) -> String {
        let scheme = if config.use_tls { "https" } else { "http" };
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(9200);
        format!("{}://{}:{}", scheme, host, port)
    }

    /// Get a reference to the connected client and base URL, or error.
    async fn get_client(&self) -> Result<(reqwest::Client, String)> {
        let guard = self.client.read().await;
        guard
            .as_ref()
            .cloned()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))
    }

    /// Execute a SQL query via the _sql endpoint.
    async fn execute_sql(
        &self,
        client: &reqwest::Client,
        base_url: &str,
        sql: &str,
        options: &QueryOptions,
    ) -> Result<QueryResult> {
        let start = std::time::Instant::now();

        let body = serde_json::json!({
            "query": sql,
            "fetch_size": options.batch_size
        });

        let resp = client
            .post(format!("{}/_sql?format=json", base_url))
            .json(&body)
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let status = resp.status();
        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if !status.is_success() {
            let msg = json["error"]["reason"]
                .as_str()
                .or_else(|| json["error"].as_str())
                .unwrap_or("Unknown Elasticsearch error");
            return Err(QueryLensError::QueryFailed(msg.to_string()));
        }

        // SQL response: { "columns": [{"name":..,"type":..}], "rows": [[...], ...] }
        let columns: Vec<ColumnInfo> = json["columns"]
            .as_array()
            .map(|cols| {
                cols.iter()
                    .map(|c| ColumnInfo {
                        name: c["name"].as_str().unwrap_or("?").to_string(),
                        data_type: c["type"].as_str().unwrap_or("keyword").to_string(),
                        nullable: true,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let rows: Vec<Vec<CellValue>> = json["rows"]
            .as_array()
            .map(|arr| arr.iter().map(|row_val| json_array_to_row(row_val)).collect())
            .unwrap_or_default();

        let row_count = rows.len();

        Ok(QueryResult {
            columns,
            rows,
            row_count,
            has_more: row_count == options.batch_size,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    /// Execute a raw REST-style request. Format: "METHOD /path\n{optional json body}"
    async fn execute_rest(
        &self,
        client: &reqwest::Client,
        base_url: &str,
        query: &str,
        options: &QueryOptions,
    ) -> Result<QueryResult> {
        let start = std::time::Instant::now();

        let (first_line, body_str) = match query.find('\n') {
            Some(pos) => (&query[..pos], query[pos + 1..].trim()),
            None => (query, ""),
        };

        let mut parts = first_line.splitn(2, ' ');
        let method = parts.next().unwrap_or("GET").to_uppercase();
        let path = parts.next().unwrap_or("/").trim();

        let url = format!("{}{}", base_url, if path.starts_with('/') { path.to_string() } else { format!("/{}", path) });

        let request = match method.as_str() {
            "GET" => client.get(&url),
            "POST" => client.post(&url),
            "PUT" => client.put(&url),
            "DELETE" => client.delete(&url),
            "HEAD" => client.head(&url),
            _ => return Err(QueryLensError::QueryFailed(format!("Unsupported HTTP method: {}", method))),
        };

        let request = if !body_str.is_empty() {
            request
                .header("Content-Type", "application/json")
                .body(body_str.to_string())
        } else {
            request
        };

        let resp = request
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let status = resp.status();
        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if !status.is_success() {
            let msg = json["error"]["reason"]
                .as_str()
                .or_else(|| json["error"].as_str())
                .unwrap_or("Elasticsearch request failed");
            return Err(QueryLensError::QueryFailed(format!("{} ({})", msg, status)));
        }

        // If response has hits.hits, flatten _source documents into rows
        if let Some(hits) = json["hits"]["hits"].as_array() {
            return Ok(flatten_hits(hits, options, start));
        }

        // Otherwise return the entire JSON as a single-cell result
        let columns = vec![ColumnInfo {
            name: "result".to_string(),
            data_type: "json".to_string(),
            nullable: false,
        }];
        let rows = vec![vec![CellValue::Json(json)]];

        Ok(QueryResult {
            columns,
            rows,
            row_count: 1,
            has_more: false,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }
}

/// Convert a JSON array row (from SQL response) into Vec<CellValue>.
fn json_array_to_row(val: &Value) -> Vec<CellValue> {
    match val.as_array() {
        Some(arr) => arr.iter().map(json_to_cell).collect(),
        None => vec![json_to_cell(val)],
    }
}

/// Convert a serde_json::Value to CellValue.
fn json_to_cell(val: &Value) -> CellValue {
    match val {
        Value::Null => CellValue::Null,
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                CellValue::Int64(i)
            } else if let Some(f) = n.as_f64() {
                CellValue::Float64(f)
            } else {
                CellValue::Text(n.to_string())
            }
        }
        Value::String(s) => CellValue::Text(s.clone()),
        Value::Array(_) | Value::Object(_) => CellValue::Json(val.clone()),
    }
}

/// Flatten hits.hits[]._source into tabular rows. Collects all unique keys as columns.
fn flatten_hits(hits: &[Value], options: &QueryOptions, start: std::time::Instant) -> QueryResult {
    // Collect all unique field names across documents to build columns
    let mut col_names: Vec<String> = Vec::new();
    let mut col_set = std::collections::HashSet::new();

    // Always include _id
    col_names.push("_id".to_string());
    col_set.insert("_id".to_string());

    for hit in hits {
        if let Some(src) = hit["_source"].as_object() {
            for key in src.keys() {
                if col_set.insert(key.clone()) {
                    col_names.push(key.clone());
                }
            }
        }
    }

    let columns: Vec<ColumnInfo> = col_names
        .iter()
        .map(|name| ColumnInfo {
            name: name.clone(),
            data_type: "dynamic".to_string(),
            nullable: true,
        })
        .collect();

    let rows: Vec<Vec<CellValue>> = hits
        .iter()
        .skip(options.offset)
        .take(options.batch_size)
        .map(|hit| {
            col_names
                .iter()
                .map(|col| {
                    if col == "_id" {
                        hit["_id"]
                            .as_str()
                            .map(|s| CellValue::Text(s.to_string()))
                            .unwrap_or(CellValue::Null)
                    } else {
                        hit["_source"]
                            .get(col)
                            .map(json_to_cell)
                            .unwrap_or(CellValue::Null)
                    }
                })
                .collect()
        })
        .collect();

    let row_count = rows.len();

    QueryResult {
        columns,
        rows,
        row_count,
        has_more: row_count == options.batch_size,
        execution_time_ms: start.elapsed().as_millis() as u64,
        affected_rows: None,
    }
}

#[async_trait]
impl DatabaseAdapter for ElasticsearchAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let base_url = Self::build_base_url(config);

        let mut client_builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(config.timeout_ms));

        if config.use_tls {
            // Accept invalid certs only if explicitly opted in via options
            if config.options.get("accept_invalid_certs") == Some(&"true".to_string()) {
                client_builder = client_builder.danger_accept_invalid_certs(true);
            }
        }

        let client = client_builder
            .build()
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        // Verify connectivity by hitting the root endpoint
        let mut req = client.get(&base_url);
        if let (Some(user), Some(pass)) = (&config.username, &config.password) {
            req = req.basic_auth(user, Some(pass));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(QueryLensError::ConnectionFailed(format!(
                "Elasticsearch returned {}",
                resp.status()
            )));
        }

        *self.client.write().await = Some((client, base_url));
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        *self.client.write().await = None;
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let (client, base_url) = match self.get_client().await {
            Ok(c) => c,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };

        match client.get(format!("{}/_cluster/health", base_url)).send().await {
            Ok(resp) if resp.status().is_success() => Ok(ConnectionStatus::Connected),
            Ok(resp) => Ok(ConnectionStatus::Error(format!("HTTP {}", resp.status()))),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, _parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let (client, base_url) = self.get_client().await?;

        let resp = client
            .get(format!("{}/_cat/indices?format=json", base_url))
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let indices = json.as_array().ok_or_else(|| {
            QueryLensError::QueryFailed("Unexpected _cat/indices response".into())
        })?;

        let mut nodes: Vec<StructureNode> = indices
            .iter()
            .filter_map(|idx| {
                let name = idx["index"].as_str()?;
                // Skip hidden/system indices
                if name.starts_with('.') {
                    return None;
                }
                let doc_count = idx["docs.count"]
                    .as_str()
                    .and_then(|s| s.parse::<i64>().ok());
                Some(StructureNode::Table {
                    name: name.to_string(),
                    row_count_estimate: doc_count,
                })
            })
            .collect();

        nodes.sort_by(|a, b| {
            let name_a = match a { StructureNode::Table { name, .. } => name, _ => "" };
            let name_b = match b { StructureNode::Table { name, .. } => name, _ => "" };
            name_a.cmp(name_b)
        });

        Ok(nodes)
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let (client, base_url) = self.get_client().await?;
        let trimmed = query.trim();

        // If query starts with an HTTP method, treat as REST request
        let first_word = trimmed.split_whitespace().next().unwrap_or("");
        let is_rest = matches!(
            first_word.to_uppercase().as_str(),
            "GET" | "POST" | "PUT" | "DELETE" | "HEAD"
        );

        if is_rest {
            self.execute_rest(&client, &base_url, trimmed, options).await
        } else {
            self.execute_sql(&client, &base_url, trimmed, options).await
        }
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed(
            "Elasticsearch does not support query cancellation".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let (client, base_url) = self.get_client().await?;

        let resp = client
            .get(&base_url)
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let json: Value = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = json["version"]["number"]
            .as_str()
            .unwrap_or("unknown");
        let cluster = json["cluster_name"]
            .as_str()
            .unwrap_or("unknown");

        Ok(format!("Elasticsearch {} (cluster: {})", version, cluster))
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
