# QueryLens

<p align="center">
  <img src="src-tauri/icons/icon.png" alt="QueryLens Logo" width="128" height="128" />
</p>

<p align="center">
  <strong>Fast, universal desktop database client built with Rust and Tauri.</strong>
</p>

<p align="center">
  <a href="https://github.com/Ydv-Suman/QueryLens/releases/latest">
    <img src="https://img.shields.io/github/v/release/Ydv-Suman/QueryLens?style=for-the-badge&label=Download&color=ff6b2b" alt="Download" />
  </a>
</p>

<p align="center">
  <a href="#features">Features</a> &bull;
  <a href="#supported-databases">Databases</a> &bull;
  <a href="#download">Download</a> &bull;
  <a href="#development">Development</a> &bull;
  <a href="#architecture">Architecture</a>
</p>

---

## Features

- **30+ databases** — SQL, NoSQL, Graph, Vector, Time-Series, Message Queues
- **Lightweight** — sub-second startup, ~80MB memory, native performance
- **Secure by default** — OS keychain for credentials, TLS support, no telemetry
- **100% local** — no cloud, no accounts, no data leaves your machine
- **Cross-platform** — macOS, Windows, Linux
- **Connection string paste** — paste `postgresql://user:pass@host/db` and go
- **Syntax highlighting** — query editor with line numbers and keyword coloring
- **Query history & saved queries** — searchable, per-connection
- **Export** — CSV and JSON export with native file dialogs
- **Structure browser** — explore databases, tables, collections, keyspaces
- **Adaptive forms** — connection dialog adapts fields per database type

## Supported Databases

| Category | Databases |
|----------|-----------|
| **SQL** | PostgreSQL, MySQL, SQLite, SQL Server, CockroachDB, ClickHouse |
| **NoSQL** | MongoDB, CouchDB, Firestore |
| **Key-Value** | Redis, DynamoDB, etcd |
| **Search** | Elasticsearch, OpenSearch, Solr |
| **Wide-Column** | Cassandra, ScyllaDB, HBase |
| **Graph** | Neo4j, ArangoDB, Neptune |
| **Vector** | Qdrant, Milvus, Weaviate, Pinecone, Chroma, pgvector |
| **Time-Series** | InfluxDB, TimescaleDB, Prometheus |
| **Message Queue** | Kafka, RabbitMQ |

> Works with managed services too — Neon, PlanetScale, MongoDB Atlas, Amazon RDS, etc.

## Download

Grab the latest release for your platform:

| Platform | Download |
|----------|----------|
| **macOS (Apple Silicon)** | [QueryLens_0.1.0_aarch64.dmg](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_aarch64.dmg) |
| **macOS (Intel)** | [QueryLens_0.1.0_x64.dmg](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_x64.dmg) |
| **Windows (installer)** | [QueryLens_0.1.0_x64-setup.exe](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_x64-setup.exe) |
| **Windows (MSI)** | [QueryLens_0.1.0_x64_en-US.msi](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_x64_en-US.msi) |
| **Linux (Debian/Ubuntu)** | [QueryLens_0.1.0_amd64.deb](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_amd64.deb) |
| **Linux (AppImage)** | [QueryLens_0.1.0_amd64.AppImage](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens_0.1.0_amd64.AppImage) |
| **Linux (RPM)** | [QueryLens-0.1.0-1.x86_64.rpm](https://github.com/Ydv-Suman/QueryLens/releases/latest/download/QueryLens-0.1.0-1.x86_64.rpm) |

Or browse all releases: [Releases](https://github.com/Ydv-Suman/QueryLens/releases)

## Build from Source

```bash
git clone https://github.com/Ydv-Suman/QueryLens.git
cd QueryLens
npm install
npm run tauri build
```

The built app will be in `src-tauri/target/release/bundle/`.

### Prerequisites

- Rust 1.70+
- Node.js 18+
- npm

## Development

```bash
npm install
npm run tauri dev
```

## Tech Stack

| Layer | Technology |
|-------|-----------|
| **Backend** | Rust, Tauri 2.x |
| **Frontend** | TypeScript, SolidJS, Vite |
| **Local State** | SQLite (sqlx) |
| **Credentials** | OS Keychain (macOS Keychain / Windows Credential Manager / Linux Secret Service) |

## Architecture

```
src-tauri/src/
├── lib.rs              # Application entry point
├── error.rs            # Centralized error handling with human-readable messages
├── db/
│   ├── adapter.rs      # DatabaseAdapter trait (core abstraction)
│   ├── types.rs        # Shared types (CellValue, StructureNode, QueryResult)
│   ├── connection.rs   # Connection manager (lifecycle, pooling)
│   └── adapters/       # Per-database implementations
│       ├── postgresql.rs
│       ├── mysql.rs
│       ├── sqlite.rs
│       ├── mongodb.rs
│       ├── redis.rs
│       ├── elasticsearch.rs
│       ├── cassandra.rs
│       ├── neo4j.rs
│       ├── clickhouse.rs
│       ├── influxdb.rs
│       └── kafka.rs
├── state/
│   ├── app_state.rs    # Local SQLite for profiles, history, saved queries
│   ├── keychain.rs     # OS credential store integration
│   └── models.rs       # Data models for persistent state
└── commands/           # Tauri IPC bridge (frontend <-> backend)
    ├── connections.rs
    ├── queries.rs
    ├── profiles.rs
    ├── history.rs
    └── export.rs

src/                    # Frontend (TypeScript + SolidJS)
├── App.tsx             # Root component
├── api.ts              # Tauri IPC client
├── types.ts            # Shared types with DB metadata
├── styles.css          # Dark theme styles
└── components/
    ├── HomePage.tsx         # Landing page with saved connections
    ├── ConnectionDialog.tsx # Adaptive connection form
    ├── QueryEditor.tsx      # Editor with syntax highlighting + line numbers
    ├── QueryTabs.tsx        # Multi-tab query workspace
    ├── ResultTable.tsx      # Paginated results with export
    ├── StructureTree.tsx    # Database structure browser
    ├── HistoryPanel.tsx     # Query history
    ├── SavedQueries.tsx     # Saved queries management
    ├── AlertDialog.tsx      # Custom styled alert modals
    └── DbIcon.tsx           # Database brand icons
```

## Security

- Passwords stored in **OS keychain** — never in plaintext files
- **No telemetry**, no analytics, no network calls except to your databases
- **No cloud sync** — everything stays on your machine
- TLS support for all connection types
- Read-only mode available per connection

## Contributing

Contributions welcome! Please open an issue first to discuss what you'd like to change.

1. Fork the repo
2. Create your branch (`git checkout -b feature/my-feature`)
3. Commit your changes
4. Push to the branch
5. Open a Pull Request

