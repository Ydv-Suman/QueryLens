// Neo4j adapter — connects via Bolt protocol using the neo4rs async driver.
// Supports Cypher queries, label/relationship browsing, and version introspection.

use async_trait::async_trait;
use neo4rs::{query, Graph};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct Neo4jAdapter {
    graph: Arc<RwLock<Option<Graph>>>,
}

impl Neo4jAdapter {
    pub fn new() -> Self {
        Self {
            graph: Arc::new(RwLock::new(None)),
        }
    }

    async fn get_graph(&self) -> Result<Graph> {
        let guard = self.graph.read().await;
        guard
            .clone()
            .ok_or_else(|| QueryLensError::ConnectionFailed("Not connected".into()))
    }
}

/// Convert a serde_json::Value to CellValue.
fn json_val_to_cell(val: &serde_json::Value) -> CellValue {
    match val {
        serde_json::Value::Null => CellValue::Null,
        serde_json::Value::Bool(b) => CellValue::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() { CellValue::Int64(i) }
            else if let Some(f) = n.as_f64() { CellValue::Float64(f) }
            else { CellValue::Text(n.to_string()) }
        }
        serde_json::Value::String(s) => CellValue::Text(s.clone()),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => CellValue::Json(val.clone()),
    }
}

#[async_trait]
impl DatabaseAdapter for Neo4jAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(7687);
        let scheme = if config.use_tls { "bolt+s" } else { "bolt" };
        let uri = format!("{scheme}://{host}:{port}");
        let user = config.username.as_deref().unwrap_or("neo4j");
        let pass = config.password.as_deref().unwrap_or("");

        let graph = Graph::new(&uri, user, pass)
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        *self.graph.write().await = Some(graph);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        self.graph.write().await.take();
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let graph = match self.get_graph().await {
            Ok(g) => g,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };

        match graph.execute(query("RETURN 1")).await {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let graph = self.get_graph().await?;

        match parent {
            None => {
                let mut nodes: Vec<StructureNode> = Vec::new();

                // Node labels
                let mut result = graph
                    .execute(query("CALL db.labels()"))
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                while let Some(row) = result
                    .next()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
                {
                    if let Ok(label) = row.get::<String>("label") {
                        nodes.push(StructureNode::Graph {
                            name: format!(":{}", label),
                        });
                    }
                }

                // Relationship types
                let mut result = graph
                    .execute(query("CALL db.relationshipTypes()"))
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                while let Some(row) = result
                    .next()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
                {
                    if let Ok(rel_type) = row.get::<String>("relationshipType") {
                        nodes.push(StructureNode::Graph {
                            name: format!("[:{}]", rel_type),
                        });
                    }
                }

                nodes.sort_by(|a, b| {
                    let na = match a { StructureNode::Graph { name } => name.as_str(), _ => "" };
                    let nb = match b { StructureNode::Graph { name } => name.as_str(), _ => "" };
                    na.cmp(nb)
                });

                Ok(nodes)
            }
            Some(_) => Ok(Vec::new()),
        }
    }

    async fn execute_query(&self, cypher: &str, options: &QueryOptions) -> Result<QueryResult> {
        let graph = self.get_graph().await?;
        let start = std::time::Instant::now();
        let trimmed = cypher.trim().trim_end_matches(';');

        let mut result = graph
            .execute(query(trimmed))
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let mut all_rows: Vec<Vec<CellValue>> = Vec::new();
        let mut col_names: Vec<String> = Vec::new();
        let mut col_set = std::collections::HashSet::new();

        while let Some(row) = result
            .next()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
        {
            // Deserialize row as a JSON map to discover keys
            if let Ok(map) = row.to::<std::collections::HashMap<String, serde_json::Value>>() {
                for key in map.keys() {
                    if col_set.insert(key.clone()) {
                        col_names.push(key.clone());
                    }
                }
                let cells: Vec<CellValue> = col_names
                    .iter()
                    .map(|key| {
                        map.get(key)
                            .map(|v| json_val_to_cell(v))
                            .unwrap_or(CellValue::Null)
                    })
                    .collect();
                all_rows.push(cells);
            }
        }

        let paged_rows: Vec<Vec<CellValue>> = all_rows
            .into_iter()
            .skip(options.offset)
            .take(options.batch_size)
            .collect();

        let columns: Vec<ColumnInfo> = col_names
            .iter()
            .map(|name| ColumnInfo {
                name: name.clone(),
                data_type: "dynamic".to_string(),
                nullable: true,
            })
            .collect();

        let row_count = paged_rows.len();

        Ok(QueryResult {
            columns,
            rows: paged_rows,
            row_count,
            has_more: row_count == options.batch_size,
            execution_time_ms: start.elapsed().as_millis() as u64,
            affected_rows: None,
        })
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed("Neo4j does not support query cancellation".into()))
    }

    async fn server_version(&self) -> Result<String> {
        let graph = self.get_graph().await?;

        let mut result = graph
            .execute(query("CALL dbms.components()"))
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        if let Some(row) = result
            .next()
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
        {
            let name = row.get::<String>("name").unwrap_or_else(|_| "Neo4j".to_string());
            let version = row.get::<String>("versions")
                .or_else(|_| row.get::<String>("version"))
                .unwrap_or_else(|_| "unknown".to_string());
            return Ok(format!("{} {}", name, version));
        }

        Ok("Neo4j (unknown version)".to_string())
    }

    fn supports_cancellation(&self) -> bool { false }
    fn supports_read_only(&self) -> bool { false }
}
