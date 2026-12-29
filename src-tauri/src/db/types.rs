// Core data types shared across all database adapters.
// These types preserve database-specific semantics without silent truncation.

use serde::{Deserialize, Serialize};

/// Supported database engines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseType {
    Postgresql,
    Mysql,
    Sqlite,
    SqlServer,
    CockroachDb,
    ClickHouse,
    MongoDB,
    CouchDb,
    Firestore,
    Redis,
    DynamoDb,
    Etcd,
    Elasticsearch,
    OpenSearch,
    Solr,
    Cassandra,
    ScyllaDb,
    HBase,
    Neo4j,
    ArangoDB,
    Neptune,
    Qdrant,
    Milvus,
    Weaviate,
    Pinecone,
    Chroma,
    PgVector,
    InfluxDb,
    TimescaleDb,
    Prometheus,
    Kafka,
    RabbitMq,
}

/// A single value from a query result. Wraps all possible types without loss.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum CellValue {
    Null,
    Bool(bool),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    Float32(f32),
    Float64(f64),
    Text(String),
    /// Arbitrary precision decimal stored as string to prevent precision loss.
    Decimal(String),
    Bytes(Vec<u8>),
    Json(serde_json::Value),
    Timestamp(String),
    Date(String),
    Time(String),
    Uuid(String),
    Array(Vec<CellValue>),
    /// For database-specific types not covered above. Rendered as string.
    Other(String),
}

/// Column metadata in a query result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

/// A batch of query results. Frontend renders one batch at a time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<CellValue>>,
    pub row_count: usize,
    pub has_more: bool,
    pub execution_time_ms: u64,
    pub affected_rows: Option<u64>,
}

/// Structural elements in a database (lazy-loaded tree nodes).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum StructureNode {
    Database { name: String },
    Schema { name: String },
    Table { name: String, row_count_estimate: Option<i64> },
    View { name: String },
    Column { name: String, data_type: String, nullable: bool, is_primary: bool },
    Index { name: String, columns: Vec<String>, unique: bool },
    Collection { name: String, document_count: Option<i64> },
    KeySpace { name: String },
    Bucket { name: String },
    Queue { name: String, message_count: Option<i64> },
    Topic { name: String, partition_count: Option<i32> },
    Graph { name: String },
    VectorCollection { name: String, vector_count: Option<i64>, dimension: Option<u32> },
}

/// Connection health status.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ConnectionStatus {
    Connected,
    Disconnected,
    Connecting,
    Error(String),
}
