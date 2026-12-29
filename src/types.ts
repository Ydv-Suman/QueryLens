// Shared TypeScript types mirroring Rust backend types.
// Keep in sync with src-tauri/src/db/types.rs and state/models.rs.

export type DatabaseType =
  | "postgresql"
  | "mysql"
  | "sqlite"
  | "sqlserver"
  | "cockroachdb"
  | "clickhouse"
  | "mongodb"
  | "couchdb"
  | "firestore"
  | "redis"
  | "dynamodb"
  | "etcd"
  | "elasticsearch"
  | "opensearch"
  | "solr"
  | "cassandra"
  | "scylladb"
  | "hbase"
  | "neo4j"
  | "arangodb"
  | "neptune"
  | "qdrant"
  | "milvus"
  | "weaviate"
  | "pinecone"
  | "chroma"
  | "pgvector"
  | "influxdb"
  | "timescaledb"
  | "prometheus"
  | "kafka"
  | "rabbitmq";

export interface ConnectionProfile {
  id: string;
  name: string;
  db_type: DatabaseType;
  host: string | null;
  port: number | null;
  username: string | null;
  database: string | null;
  use_tls: boolean;
  read_only: boolean;
  timeout_ms: number;
  options: Record<string, string>;
  created_at: string;
  updated_at: string;
}

export interface ConnectionInfo {
  id: string;
  name: string;
  db_type: DatabaseType;
  status: ConnectionStatus;
  read_only: boolean;
}

export type ConnectionStatus =
  | "Connected"
  | "Disconnected"
  | "Connecting"
  | { Error: string };

export interface CellValue {
  type: string;
  value: unknown;
}

export interface ColumnInfo {
  name: string;
  data_type: string;
  nullable: boolean;
}

export interface QueryResult {
  columns: ColumnInfo[];
  rows: CellValue[][];
  row_count: number;
  has_more: boolean;
  execution_time_ms: number;
  affected_rows: number | null;
}

export interface StructureNode {
  kind: string;
  name: string;
  [key: string]: unknown;
}

export interface SavedQuery {
  id: string;
  name: string;
  query: string;
  connection_id: string | null;
  created_at: string;
  updated_at: string;
}

export interface QueryHistoryEntry {
  id: string;
  connection_id: string;
  connection_name: string;
  query: string;
  execution_time_ms: number;
  row_count: number | null;
  error: string | null;
  executed_at: string;
}

export interface AppError {
  code: string;
  message: string;
}

// Database type metadata for UI display
export const DB_TYPE_INFO: Record<
  string,
  { label: string; category: string; defaultPort: number | null }
> = {
  postgresql: { label: "PostgreSQL", category: "SQL", defaultPort: 5432 },
  mysql: { label: "MySQL", category: "SQL", defaultPort: 3306 },
  sqlite: { label: "SQLite", category: "SQL", defaultPort: null },
  sqlserver: { label: "SQL Server", category: "SQL", defaultPort: 1433 },
  cockroachdb: { label: "CockroachDB", category: "SQL", defaultPort: 26257 },
  clickhouse: { label: "ClickHouse", category: "SQL", defaultPort: 9000 },
  mongodb: { label: "MongoDB", category: "Document", defaultPort: 27017 },
  redis: { label: "Redis", category: "Key-Value", defaultPort: 6379 },
  elasticsearch: { label: "Elasticsearch", category: "Search", defaultPort: 9200 },
  cassandra: { label: "Cassandra", category: "Wide-Column", defaultPort: 9042 },
  neo4j: { label: "Neo4j", category: "Graph", defaultPort: 7687 },
  qdrant: { label: "Qdrant", category: "Vector", defaultPort: 6334 },
  influxdb: { label: "InfluxDB", category: "Time-Series", defaultPort: 8086 },
  kafka: { label: "Kafka", category: "Message Queue", defaultPort: 9092 },
};
