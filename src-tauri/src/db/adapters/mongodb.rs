// MongoDB adapter — handles MongoDB connections using the official async driver.
// Supports shell-style queries (db.col.find), raw JSON commands, and simple commands like show dbs.

use async_trait::async_trait;
use mongodb::bson::{doc, Bson, Document};
use mongodb::Client;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::db::adapter::{ConnectionConfig, DatabaseAdapter, QueryOptions};
use crate::db::types::*;
use crate::error::{QueryLensError, Result};

pub struct MongoDbAdapter {
    client: Arc<RwLock<Option<Client>>>,
    /// The default database from the connection config.
    default_db: Arc<RwLock<Option<String>>>,
}

impl MongoDbAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
            default_db: Arc::new(RwLock::new(None)),
        }
    }

    fn build_connection_string(config: &ConnectionConfig) -> String {
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(27017);
        let user = config.username.as_deref().unwrap_or("");
        let db = config.database.as_deref().unwrap_or("admin");

        if user.is_empty() {
            format!("mongodb://{}:{}/{}", host, port, db)
        } else {
            let pw = config.password.as_deref().unwrap_or("");
            let auth_source = config.options.get("authSource")
                .map(|s| s.as_str())
                .unwrap_or("admin");
            format!(
                "mongodb://{}:{}@{}:{}/{}?authSource={}",
                urlencoding(user),
                urlencoding(pw),
                host,
                port,
                db,
                auth_source
            )
        }
    }

    /// Get the default database name, falling back to "admin".
    async fn db_name(&self) -> String {
        self.default_db
            .read()
            .await
            .clone()
            .unwrap_or_else(|| "admin".to_string())
    }

    /// Acquire a reference to the connected client or error.
    async fn get_client(&self) -> Result<Client> {
        let guard = self.client.read().await;
        guard
            .clone()
            .ok_or_else(|| QueryLensError::ConnectionFailed("Not connected".into()))
    }
}

/// Minimal URL encoding for connection string components.
fn urlencoding(s: &str) -> String {
    s.replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace('@', "%40")
        .replace(':', "%3A")
        .replace('/', "%2F")
}

/// Convert a BSON value to our CellValue type.
fn bson_to_cell(val: &Bson) -> CellValue {
    match val {
        Bson::Null => CellValue::Null,
        Bson::Boolean(b) => CellValue::Bool(*b),
        Bson::Int32(i) => CellValue::Int32(*i),
        Bson::Int64(i) => CellValue::Int64(*i),
        Bson::Double(f) => CellValue::Float64(*f),
        Bson::String(s) => CellValue::Text(s.clone()),
        Bson::ObjectId(oid) => CellValue::Text(oid.to_hex()),
        Bson::DateTime(dt) => CellValue::Timestamp(dt.to_string()),
        Bson::Binary(bin) => CellValue::Bytes(bin.bytes.clone()),
        Bson::Decimal128(d) => CellValue::Decimal(d.to_string()),
        Bson::RegularExpression(re) => CellValue::Text(format!("/{}/{}", re.pattern, re.options)),
        Bson::Array(arr) => {
            CellValue::Array(arr.iter().map(bson_to_cell).collect())
        }
        Bson::Document(doc) => {
            // Convert document to serde_json::Value for the Json variant
            match mongodb::bson::to_bson(doc)
                .ok()
                .and_then(|b| serde_json::to_value(&b).ok())
            {
                Some(v) => CellValue::Json(v),
                None => CellValue::Text(format!("{:?}", doc)),
            }
        }
        Bson::Timestamp(ts) => CellValue::Other(format!("Timestamp({}, {})", ts.time, ts.increment)),
        other => CellValue::Other(format!("{:?}", other)),
    }
}

/// Flatten a BSON document into column names and cell values.
/// Top-level keys become columns; nested documents become Json cells.
fn doc_to_row(doc: &Document, columns: &[String]) -> Vec<CellValue> {
    columns
        .iter()
        .map(|col| {
            doc.get(col)
                .map(bson_to_cell)
                .unwrap_or(CellValue::Null)
        })
        .collect()
}

/// Collect all unique top-level keys across documents to build a column list.
fn collect_columns(docs: &[Document]) -> Vec<String> {
    let mut seen = indexmap::IndexMap::new();
    // Always put _id first if present
    for doc in docs {
        if doc.contains_key("_id") && !seen.contains_key("_id") {
            seen.insert("_id".to_string(), ());
        }
    }
    for doc in docs {
        for key in doc.keys() {
            if !seen.contains_key(key) {
                seen.insert(key.to_string(), ());
            }
        }
    }
    seen.into_keys().collect()
}

/// Parse a shell-style query like `db.collectionName.find({...})`.
/// Returns (collection, operation, argument_json) if matched.
fn parse_shell_query(query: &str) -> Option<(String, String, String)> {
    let trimmed = query.trim().trim_end_matches(';');
    // Match db.collection.operation(...)
    let re_parts: Vec<&str> = trimmed.splitn(3, '.').collect();
    if re_parts.len() < 3 || re_parts[0] != "db" {
        return None;
    }
    let collection = re_parts[1].to_string();
    let rest = re_parts[2..].join(".");

    // Extract operation and args: find({...}), countDocuments({...}), etc.
    let paren_pos = rest.find('(')?;
    let operation = rest[..paren_pos].to_string();
    let args_raw = rest[paren_pos + 1..].trim_end_matches(')').trim().to_string();
    let args = if args_raw.is_empty() {
        "{}".to_string()
    } else {
        args_raw
    };
    Some((collection, operation, args))
}

/// Convert relaxed MongoDB shell JSON to strict JSON.
/// Handles unquoted keys: `{ name: "val" }` → `{ "name": "val" }`.
/// Also handles `$set`, `$gt`, etc. and `true`/`false`/`null` values.
fn relaxed_json(input: &str) -> String {
    let mut result = String::with_capacity(input.len() + 32);
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let c = chars[i];

        // Skip strings verbatim
        if c == '"' {
            result.push(c);
            i += 1;
            while i < len && chars[i] != '"' {
                if chars[i] == '\\' {
                    result.push(chars[i]);
                    i += 1;
                    if i < len {
                        result.push(chars[i]);
                        i += 1;
                    }
                } else {
                    result.push(chars[i]);
                    i += 1;
                }
            }
            if i < len { result.push(chars[i]); i += 1; }
            continue;
        }

        // Handle MongoDB constructors: new Date(), ObjectId(), etc.
        if c == 'n' && i + 7 < len && &input[i..i+4] == "new " {
            let after_new = &input[i+4..];
            if let Some(constructor_result) = try_parse_constructor(after_new) {
                result.push_str(&constructor_result.0);
                i += 4 + constructor_result.1;
                continue;
            }
        }
        // ObjectId("...") without new
        if (c == 'O' || c == 'I' || c == 'N' || c == 'T') && !is_key_position(&result) {
            if let Some(constructor_result) = try_parse_constructor(&input[i..]) {
                result.push_str(&constructor_result.0);
                i += constructor_result.1;
                continue;
            }
        }

        // Unquoted key: identifier (including $-prefixed) followed by ':'
        if (c.is_alphabetic() || c == '_' || c == '$') && is_key_position(&result) {
            let start = i;
            while i < len && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            let word = &input[start..i];
            // Skip whitespace to check for ':'
            let mut j = i;
            while j < len && chars[j].is_whitespace() { j += 1; }
            if j < len && chars[j] == ':' {
                // It's a key — quote it
                result.push('"');
                result.push_str(word);
                result.push('"');
            } else {
                // It's a value (true/false/null or unquoted string)
                result.push_str(word);
            }
            continue;
        }

        result.push(c);
        i += 1;
    }

    result
}

/// Try to parse a MongoDB constructor like Date(), ObjectId("..."), ISODate("..."), NumberLong(123).
/// Returns (json_replacement, chars_consumed) or None.
fn try_parse_constructor(input: &str) -> Option<(String, usize)> {
    let constructors = ["Date(", "ISODate(", "ObjectId(", "Timestamp(", "NumberLong(", "NumberInt(", "NumberDecimal("];
    for ctor in &constructors {
        if input.starts_with(ctor) {
            let paren_start = ctor.len() - 1;
            // Find matching closing paren
            let rest = &input[paren_start + 1..];
            let close = rest.find(')')?;
            let arg = rest[..close].trim();
            let consumed = paren_start + 1 + close + 1;

            let name = &ctor[..ctor.len() - 1];
            let replacement = match name {
                "Date" | "ISODate" => {
                    if arg.is_empty() {
                        // new Date() → current ISO timestamp
                        format!("\"{}\"", chrono::Utc::now().to_rfc3339())
                    } else {
                        // new Date("2024-01-01") → pass through as string
                        arg.to_string()
                    }
                }
                "ObjectId" => {
                    if arg.is_empty() { "null".to_string() }
                    else { arg.to_string() }
                }
                "NumberLong" | "NumberInt" | "NumberDecimal" => {
                    // Strip quotes if present
                    arg.trim_matches('"').trim_matches('\'').to_string()
                }
                "Timestamp" => {
                    format!("\"Timestamp({})\"", arg)
                }
                _ => arg.to_string(),
            };

            return Some((replacement, consumed));
        }
    }
    None
}

/// Check if current position in output is where a JSON key would appear
/// (after `{`, `[`, or `,` ignoring whitespace).
fn is_key_position(output: &str) -> bool {
    for c in output.chars().rev() {
        match c {
            ' ' | '\t' | '\n' | '\r' => continue,
            '{' | ',' | '[' => return true,
            _ => return false,
        }
    }
    true
}

/// Parse relaxed JSON into a BSON Document, falling back to strict parse.
fn parse_relaxed<T: serde::de::DeserializeOwned>(input: &str) -> std::result::Result<T, serde_json::Error> {
    serde_json::from_str(input)
        .or_else(|_| serde_json::from_str(&relaxed_json(input)))
}

fn docs_to_query_result(docs: Vec<Document>, start: std::time::Instant, options: &QueryOptions) -> QueryResult {
    let col_names = collect_columns(&docs);
    let columns: Vec<ColumnInfo> = col_names
        .iter()
        .map(|name| ColumnInfo {
            name: name.clone(),
            data_type: "bson".to_string(),
            nullable: true,
        })
        .collect();
    let rows: Vec<Vec<CellValue>> = docs.iter().map(|d| doc_to_row(d, &col_names)).collect();
    let row_count = rows.len();
    let has_more = row_count == options.batch_size;

    QueryResult {
        columns,
        rows,
        row_count,
        has_more,
        execution_time_ms: start.elapsed().as_millis() as u64,
        affected_rows: None,
    }
}

#[async_trait]
impl DatabaseAdapter for MongoDbAdapter {
    async fn connect(&mut self, config: &ConnectionConfig) -> Result<()> {
        let url = Self::build_connection_string(config);
        let mut client_options = mongodb::options::ClientOptions::parse(&url)
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        client_options.connect_timeout =
            Some(std::time::Duration::from_millis(config.timeout_ms));
        client_options.server_selection_timeout =
            Some(std::time::Duration::from_millis(config.timeout_ms));

        if config.use_tls {
            client_options.tls = Some(mongodb::options::Tls::Enabled(Default::default()));
        }

        let client =
            Client::with_options(client_options).map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        // Verify connectivity with a ping
        client
            .database("admin")
            .run_command(doc! { "ping": 1 })
            .await
            .map_err(|e| QueryLensError::ConnectionFailed(e.to_string()))?;

        *self.client.write().await = Some(client);
        *self.default_db.write().await = config.database.clone();
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        // Drop the client; the driver cleans up connections.
        self.client.write().await.take();
        Ok(())
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        let client = match self.get_client().await {
            Ok(c) => c,
            Err(_) => return Ok(ConnectionStatus::Disconnected),
        };

        match client
            .database("admin")
            .run_command(doc! { "ping": 1 })
            .await
        {
            Ok(_) => Ok(ConnectionStatus::Connected),
            Err(e) => Ok(ConnectionStatus::Error(e.to_string())),
        }
    }

    async fn list_structures(&self, parent: Option<&str>) -> Result<Vec<StructureNode>> {
        let client = self.get_client().await?;

        match parent {
            // Top level: list databases
            None => {
                let dbs = client
                    .list_database_names()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                Ok(dbs
                    .into_iter()
                    .map(|name| StructureNode::Database { name })
                    .collect())
            }
            // Database level: list collections
            Some(db_name) => {
                let collections = client
                    .database(db_name)
                    .list_collection_names()
                    .await
                    .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                Ok(collections
                    .into_iter()
                    .map(|name| StructureNode::Collection {
                        name,
                        document_count: None,
                    })
                    .collect())
            }
        }
    }

    async fn execute_query(&self, query: &str, options: &QueryOptions) -> Result<QueryResult> {
        let client = self.get_client().await?;
        let db_name = self.db_name().await;
        let db = client.database(&db_name);
        let start = std::time::Instant::now();
        let trimmed = query.trim();

        // 1. Simple shell commands
        let lower = trimmed.to_lowercase();
        if lower == "show dbs" || lower == "show databases" {
            let dbs = client
                .list_database_names()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
            let columns = vec![ColumnInfo {
                name: "database".to_string(),
                data_type: "string".to_string(),
                nullable: false,
            }];
            let rows: Vec<Vec<CellValue>> = dbs
                .into_iter()
                .map(|name| vec![CellValue::Text(name)])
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

        if lower == "show collections" || lower == "show tables" {
            let cols = db
                .list_collection_names()
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;
            let columns = vec![ColumnInfo {
                name: "collection".to_string(),
                data_type: "string".to_string(),
                nullable: false,
            }];
            let rows: Vec<Vec<CellValue>> = cols
                .into_iter()
                .map(|name| vec![CellValue::Text(name)])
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

        // 2. Shell-style: db.collection.operation(...)
        if let Some((collection, operation, args_json)) = parse_shell_query(trimmed) {
            let coll = db.collection::<Document>(&collection);

            match operation.as_str() {
                "find" => {
                    let filter: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid filter JSON: {}", e)))?;

                    use futures::TryStreamExt;
                    let docs: Vec<Document> = coll
                        .find(filter)
                        .skip(options.offset as u64)
                        .limit(options.batch_size as i64)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
                        .try_collect()
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(docs_to_query_result(docs, start, options));
                }
                "countDocuments" | "count" => {
                    let filter: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid filter JSON: {}", e)))?;

                    let count = coll
                        .count_documents(filter)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: vec![ColumnInfo {
                            name: "count".to_string(),
                            data_type: "int64".to_string(),
                            nullable: false,
                        }],
                        rows: vec![vec![CellValue::Int64(count as i64)]],
                        row_count: 1,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: None,
                    });
                }
                "insertOne" => {
                    let doc: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid document JSON: {}", e)))?;

                    coll.insert_one(doc)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: Some(1),
                    });
                }
                "insertMany" => {
                    let docs: Vec<Document> = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid documents JSON: {}", e)))?;
                    let count = docs.len() as u64;

                    coll.insert_many(docs)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: Some(count),
                    });
                }
                "deleteMany" => {
                    let filter: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid filter JSON: {}", e)))?;

                    let result = coll
                        .delete_many(filter)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: Some(result.deleted_count),
                    });
                }
                "deleteOne" => {
                    let filter: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid filter JSON: {}", e)))?;

                    let result = coll
                        .delete_one(filter)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: Some(result.deleted_count),
                    });
                }
                "updateOne" | "updateMany" => {
                    // Expect [filter, update] as a JSON array
                    let relaxed_args = relaxed_json(&args_json);
                    let pair: Vec<Document> = serde_json::from_str(&format!("[{}]", relaxed_args))
                        .or_else(|_| parse_relaxed(&args_json))
                        .map_err(|e| QueryLensError::QueryFailed(format!("Expected [filter, update]: {}", e)))?;
                    if pair.len() < 2 {
                        return Err(QueryLensError::QueryFailed("Expected (filter, update) arguments".into()));
                    }
                    let filter = pair[0].clone();
                    let update = pair[1].clone();

                    let modified = if operation == "updateOne" {
                        coll.update_one(filter, update)
                            .await
                            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
                            .modified_count
                    } else {
                        coll.update_many(filter, update)
                            .await
                            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?
                            .modified_count
                    };

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: Some(modified),
                    });
                }
                "findOne" => {
                    let filter: Document = parse_relaxed(&args_json)
                        .map_err(|e| QueryLensError::QueryFailed(format!("Invalid filter JSON: {}", e)))?;

                    let doc = coll
                        .find_one(filter)
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    let docs = doc.into_iter().collect::<Vec<_>>();
                    return Ok(docs_to_query_result(docs, start, options));
                }
                "drop" => {
                    coll.drop()
                        .await
                        .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

                    return Ok(QueryResult {
                        columns: Vec::new(),
                        rows: Vec::new(),
                        row_count: 0,
                        has_more: false,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                        affected_rows: None,
                    });
                }
                other => {
                    return Err(QueryLensError::QueryFailed(format!(
                        "Unsupported operation: '{}'. Supported: find, findOne, countDocuments, insertOne, insertMany, updateOne, updateMany, deleteOne, deleteMany, drop",
                        other
                    )));
                }
            }
        }

        // 3. Raw JSON command: {"find": "collection", "filter": {...}}
        if trimmed.starts_with('{') {
            let command: Document = parse_relaxed(trimmed)
                .map_err(|e| QueryLensError::QueryFailed(format!("Invalid JSON command: {}", e)))?;

            let result = db
                .run_command(command)
                .await
                .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

            // If the result has a "cursor" with "firstBatch", extract those docs
            if let Some(Bson::Document(cursor)) = result.get("cursor") {
                if let Some(Bson::Array(batch)) = cursor.get("firstBatch") {
                    let docs: Vec<Document> = batch
                        .iter()
                        .filter_map(|b| b.as_document().cloned())
                        .collect();
                    return Ok(docs_to_query_result(docs, start, options));
                }
            }

            // Otherwise return the whole result as a single Json cell
            let json_val = serde_json::to_value(&result)
                .unwrap_or(serde_json::Value::String(format!("{:?}", result)));
            return Ok(QueryResult {
                columns: vec![ColumnInfo {
                    name: "result".to_string(),
                    data_type: "json".to_string(),
                    nullable: false,
                }],
                rows: vec![vec![CellValue::Json(json_val)]],
                row_count: 1,
                has_more: false,
                execution_time_ms: start.elapsed().as_millis() as u64,
                affected_rows: None,
            });
        }

        Err(QueryLensError::QueryFailed(format!(
            "Unrecognized query format. Use db.collection.find({{}}), raw JSON commands, or 'show dbs'/'show collections'."
        )))
    }

    async fn cancel_query(&self) -> Result<()> {
        Err(QueryLensError::QueryFailed(
            "Query cancellation is not supported for MongoDB".into(),
        ))
    }

    async fn server_version(&self) -> Result<String> {
        let client = self.get_client().await?;
        let result = client
            .database("admin")
            .run_command(doc! { "buildInfo": 1 })
            .await
            .map_err(|e| QueryLensError::QueryFailed(e.to_string()))?;

        let version = result
            .get_str("version")
            .unwrap_or("unknown")
            .to_string();
        Ok(format!("MongoDB {}", version))
    }

    fn supports_cancellation(&self) -> bool {
        false
    }

    fn supports_read_only(&self) -> bool {
        false
    }
}
