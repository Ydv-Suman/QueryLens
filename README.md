# QueryLens

Fast, universal desktop database client built with Rust and Tauri.

## Features

- **Universal database support** — SQL, Document, Key-Value, Search, Wide-Column, Graph, Vector, Time-Series, Message Queues
- **Minimal memory footprint** — sub-second startup, <80MB idle, <100ms UI response
- **Secure by default** — OS keychain for credentials, TLS verification, no cloud sync
- **All data local** — connection profiles, query history, saved queries stay on your machine
- **Cross-platform** — macOS, Windows, Linux

## Supported Databases

| Category | Databases |
|----------|-----------|
| SQL | PostgreSQL, MySQL, MariaDB, SQLite, SQL Server, CockroachDB, ClickHouse |
| Document | MongoDB, CouchDB, Firebase Firestore |
| Key-Value | Redis, DynamoDB, etcd |
| Search | Elasticsearch, OpenSearch, Apache Solr |
| Wide-Column | Apache Cassandra, ScyllaDB, HBase |
| Graph | Neo4j, ArangoDB, Amazon Neptune |
| Vector | Qdrant, Milvus, Weaviate, Pinecone, Chroma, pgvector |
| Time-Series | InfluxDB, TimescaleDB, Prometheus |
| Message Queue | Kafka, RabbitMQ |

## Tech Stack

- **Backend**: Rust (Tauri 2.x)
- **Frontend**: TypeScript + Vite
- **Local State**: SQLite (via sqlx)
- **Credentials**: OS Keychain (macOS Keychain / Windows Credential Manager / Linux Secret Service)

## Development

### Prerequisites

- Rust 1.70+
- Node.js 18+
- npm

### Setup

```bash
npm install
npm run tauri dev
```

### Build

```bash
npm run tauri build
```

## Architecture

```
src-tauri/src/
├── lib.rs              # Application entry point
├── error.rs            # Centralized error handling
├── db/
│   ├── adapter.rs      # DatabaseAdapter trait (core abstraction)
│   ├── types.rs        # Shared data types (CellValue, StructureNode, etc.)
│   ├── connection.rs   # Connection manager (lifecycle, pooling)
│   └── adapters/       # Per-database implementations
│       ├── postgresql.rs
│       ├── mysql.rs
│       └── sqlite.rs
├── state/
│   ├── app_state.rs    # Local SQLite for profiles, history, saved queries
│   ├── keychain.rs     # OS credential store integration
│   └── models.rs       # Data models for persistent state
└── commands/           # Tauri IPC bridge (frontend <-> backend)
    ├── connections.rs
    ├── queries.rs
    ├── profiles.rs
    └── history.rs

src/                    # Frontend (TypeScript)
├── main.ts
├── styles.css
└── components/
```

## License

MIT
