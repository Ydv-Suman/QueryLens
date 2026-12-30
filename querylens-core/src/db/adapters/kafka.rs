// Kafka adapter — connects via reqwest to Kafka REST Proxy or Confluent Platform.
// Supports listing topics, consuming messages, and producing messages.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct KafkaAdapter {
    client: Arc<RwLock<Option<(reqwest::Client, String)>>>,
}

impl KafkaAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    fn build_base_url(config: &ConnectionConfig) -> String {
        let scheme = if config.use_tls { "https" } else { "http" };
        let host = config.host.as_deref().unwrap_or("localhost");
        // Kafka REST Proxy default port is 8082
        let port = config.port.unwrap_or(8082);
        format!("{}://{}:{}", scheme, host, port)
    }

    async fn get_client(&self) -> Result<(reqwest::Client, String)> {
        let guard = self.client.read().await;
        guard
            .as_ref()
            .cloned()
            .ok_or(QueryLensError::ConnectionFailed("Not connected".into()))
    }
}

#[async_trait]
impl DatabaseAdapter for KafkaAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let base_url = Self::build_base_url(config);

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(config.timeout_ms))
            .build()
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        // Verify connectivity by listing topics
        let resp = client
            .get(format!("{}/topics", base_url))
            .header("Accept", "application/vnd.kafka.v2+json")
            .send()
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(QueryLensError::ConnectionFailed(format!(
                "Kafka REST Proxy returned {}",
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

        match client
            .get(format!("{}/topics", base_url))
            .header("Accept", "application/vnd.kafka.v2+json")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => Ok(ConnectionStatus::Connected),
            Ok(resp) => Ok(ConnectionStatus::Error(format!("HTTP {}", resp.status()))),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, _parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let (client, base_url) = self.get_client().await?;

        let resp = client
            .get(format!("{}/topics", base_url))
            .header("Accept", "application/vnd.kafka.v2+json")
            .send()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let topics: Vec<String> = resp
            .json()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let mut nodes: Vec<StructureNode> = topics
            .into_iter()
            .filter(|t| !t.starts_with('_')) // hide internal topics
            .map(|name| StructureNode::Topic {
                name,
                partition_count: None,
            })
            .collect();
        nodes.sort_by(|a, b| {
            let na = match a {
                StructureNode::Topic { name, .. } => name.as_str(),
                _ => "",
            };
            let nb = match b {
                StructureNode::Topic { name, .. } => name.as_str(),
                _ => "",
            };
            na.cmp(nb)
        });
        Ok(nodes)
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let (client, base_url) = self.get_client().await?;
        let start = std::time::Instant::now();
        let trimmed = query.trim();
        let lower = trimmed.to_lowercase();

        // "show topics" or "list topics"
        if lower == "show topics" || lower == "list topics" {
            let nodes = self.list_structures(None).await?;
            let columns = vec![ColumnInfo {
                name: "topic".to_string(),
                data_type: "string".to_string(),
                nullable: false,
            }];
            let rows: Vec<Vec<CellValue>> = nodes
                .into_iter()
                .map(|n| {
                    let name = match n {
                        StructureNode::Topic { name, .. } => name,
                        _ => String::new(),
                    };
                    vec![CellValue::Text(name)]
                })
                .collect();
            let row_count = rows.len();
            return Ok(QueryResult {
                columns,
                rows,
                row_count,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        // "describe topic_name" — get topic metadata
        if lower.starts_with("describe ") {
            let topic = trimmed[9..].trim();
            let resp = client
                .get(format!("{}/topics/{}", base_url, topic))
                .header("Accept", "application/vnd.kafka.v2+json")
                .send()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

            let json: Value = resp
                .json()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

            return Ok(QueryResult {
                columns: vec![ColumnInfo {
                    name: "metadata".to_string(),
                    data_type: "json".to_string(),
                    nullable: false,
                }],
                rows: vec![vec![CellValue::Json(json)]],
                row_count: 1,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        // "consume topic_name [from_beginning]" — read messages
        if lower.starts_with("consume ") {
            let parts: Vec<&str> = trimmed[8..].trim().split_whitespace().collect();
            let topic = parts.first().unwrap_or(&"");

            // Create a temporary consumer instance
            let consumer_group = format!("querylens-{}", uuid::Uuid::new_v4());
            let create_resp = client
                .post(format!(
                    "{}/consumers/{}",
                    base_url, consumer_group
                ))
                .header("Content-Type", "application/vnd.kafka.v2+json")
                .json(&serde_json::json!({
                    "auto.offset.reset": "earliest",
                    "auto.commit.enable": "false"
                }))
                .send()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

            if !create_resp.status().is_success() {
                let err: Value = create_resp.json().await.unwrap_or(Value::Null);
                return Err(QueryLensError::QueryFailed(format!(
                    "Failed to create consumer: {}",
                    err
                )));
            }

            let consumer_info: Value = create_resp.json().await.unwrap_or(Value::Null);
            let base_uri = consumer_info["base_uri"]
                .as_str()
                .unwrap_or("")
                .to_string();

            // Subscribe to topic
            let _ = client
                .post(format!("{}/subscription", base_uri))
                .header("Content-Type", "application/vnd.kafka.v2+json")
                .json(&serde_json::json!({ "topics": [topic] }))
                .send()
                .await;

            // Consume messages
            let records_resp = client
                .get(format!("{}/records", base_uri))
                .header("Accept", "application/vnd.kafka.json.v2+json")
                .send()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

            let records: Vec<Value> = records_resp.json().await.unwrap_or_default();

            // Cleanup consumer
            let _ = client.delete(&base_uri).send().await;

            let columns = vec![
                ColumnInfo { name: "partition".to_string(), data_type: "int".to_string(), nullable: false },
                ColumnInfo { name: "offset".to_string(), data_type: "int64".to_string(), nullable: false },
                ColumnInfo { name: "key".to_string(), data_type: "string".to_string(), nullable: true },
                ColumnInfo { name: "value".to_string(), data_type: "json".to_string(), nullable: true },
            ];

            let rows: Vec<Vec<CellValue>> = records
                .iter()
                .skip(options.offset)
                .take(options.batch_size)
                .map(|r| {
                    vec![
                        r["partition"].as_i64().map(CellValue::Int64).unwrap_or(CellValue::Null),
                        r["offset"].as_i64().map(CellValue::Int64).unwrap_or(CellValue::Null),
                        r["key"].as_str().map(|s| CellValue::Text(s.to_string())).unwrap_or(CellValue::Null),
                        CellValue::Json(r["value"].clone()),
                    ]
                })
                .collect();

            let row_count = rows.len();
            return Ok(QueryResult {
                columns,
                rows,
                row_count,
                has_more: row_count == options.batch_size,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        Err(QueryLensError::QueryFailed(
            "Supported commands: 'show topics', 'describe <topic>', 'consume <topic>'".into(),
        ))
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed(
            "Kafka does not support query cancellation".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        // Kafka REST Proxy doesn't expose a version endpoint directly
        Ok("Kafka (via REST Proxy)".to_string())
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
