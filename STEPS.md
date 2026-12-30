# QueryLens — Implementation Steps

## Phase 1: Foundation ✅
**Goal: Empty app that launches fast on all platforms**

1. ✅ Init Tauri 2.x project with Rust backend + SolidJS frontend
2. ✅ Project structure (src-tauri/ + src/)
3. ✅ Core `DatabaseAdapter` trait (connect, disconnect, test, list_structures, execute_query, cancel_query, server_version)
4. ✅ Local SQLite for app state (connection profiles, history, saved queries)
5. ✅ OS keychain integration
6. ✅ Connection profile CRUD (create, edit, test, delete)
7. ✅ TLS certificate verification
8. **Checkpoint: App launches, connects to nothing, stores profiles securely** ✅

## Phase 2: First Database — PostgreSQL ✅
**Goal: Connect to Postgres, browse, query, see results**

1. ✅ `PostgresAdapter` using sqlx
2. ✅ Schema browser: databases → schemas → tables/views → columns/indexes (lazy-loaded)
3. ✅ SQL editor with syntax highlighting (custom lightweight implementation)
4. ✅ Query execution with bounded batch results
5. ✅ Paginated result table with Load More
6. ✅ Bounded batch fetching (configurable page size)
7. ✅ Query cancellation (pg_cancel_backend)
8. ✅ Connection timeout + graceful failure handling
9. ✅ Data type preservation (numeric, timestamp, json, bytea, uuid, etc.)
10. **Checkpoint: Full Postgres workflow end-to-end** ✅

## Phase 3: SQL Family Expansion ✅
**Goal: MySQL, SQLite, SQL Server**

1. ✅ `MysqlAdapter` (sqlx — covers MariaDB too)
2. ✅ `SqliteAdapter` (sqlx — local file connections)
3. ✅ `SqlServerAdapter` (tiberius crate — TDS protocol)
4. ✅ Per-dialect syntax highlighting (SQL, CQL, Cypher, Redis, MongoDB, ES DSL, InfluxQL)
5. ✅ Per-database structure browsing
6. ✅ Per-database cancellation support
7. **Checkpoint: All SQL databases browsable and queryable** ✅

## Phase 4: Core UX Polish ✅
**Goal: Multi-connection workspace, saved queries, history**

1. ✅ Tab-based multi-connection workspace
2. ✅ Saved queries (per-connection and global)
3. ✅ Query execution history with timestamps
4. ✅ Read-only connection mode (enforced — rejects write keywords)
5. ✅ Edit preview — DDL/DML confirmation dialog before execution
6. ✅ Export: CSV, JSON — streamed to file with native dialogs
7. ✅ Memory release on tab close (disconnect + state cleanup)
8. ✅ Error display (clear messages, no credential leaks, human-readable simplification)
9. ✅ Cancel button in UI (wired to backend cancel_query)
10. ✅ Query validation (empty check, 1MB size limit)
11. **Checkpoint: Polished SQL client** ✅

## Phase 5: Document + Key-Value ✅
**Goal: MongoDB, Redis**

1. ✅ `MongoAdapter` (mongodb crate) — collections, documents, indexes
2. ✅ MongoDB filter/aggregation editor (with dedicated keyword highlighting)
3. ✅ `RedisAdapter` (redis-rs) — key browser, command editor
4. ~~CouchDB, Firestore, DynamoDB, etcd~~ — **Cut** (cloud-only or out of scope)
5. **Checkpoint: Document and KV databases browsable** ✅

## Phase 6: Search + Wide-Column + Graph ✅
**Goal: Elasticsearch, Cassandra, Neo4j**

1. ✅ `ElasticsearchAdapter` — indices, mappings, Query DSL editor
2. ✅ OpenSearch (wire-compatible, shares Elasticsearch adapter)
3. ✅ `CassandraAdapter` (scylla-rust-driver — works for Cassandra + ScyllaDB)
4. ✅ CQL editor with keyspace/table browser
5. ✅ `Neo4jAdapter` (neo4rs) — Cypher editor with keyword highlighting
6. ~~Solr, HBase, ArangoDB, Neptune~~ — **Cut** (Neptune = cloud-only, others = low priority)
7. **Checkpoint: Search, wide-column, graph databases operational** ✅

## Phase 7: Time-Series + Message Queues ✅
**Goal: Remaining database categories**

1. ✅ `InfluxDBAdapter` — InfluxQL keyword highlighting
2. ✅ TimescaleDB (Postgres wire-compatible, shares PostgreSQL adapter)
3. ✅ pgvector (Postgres extension, shares PostgreSQL adapter)
4. ✅ `KafkaAdapter` — topic listing, partition info, message inspection
5. ✅ CockroachDB (Postgres wire-compatible, shares PostgreSQL adapter)
6. ✅ `ClickHouseAdapter`
7. ~~Vector DBs (Qdrant, Milvus, Weaviate, Pinecone, Chroma)~~ — **Cut** (need dedicated search UIs)
8. ~~Prometheus, RabbitMQ~~ — **Cut** (non-database / no login rule)
9. **Checkpoint: All supported database categories covered** ✅

## Phase 8: Security Hardening ✅
**Goal: Lock down security**

1. ✅ Credential handling via OS keychain (never plaintext)
2. ✅ TLS support per adapter
3. ✅ Input validation at trust boundaries (query length, empty check)
4. ✅ Read-only enforcement (keyword-based write rejection with comment stripping)
5. ✅ Error message sanitization (no credential leaks, human-readable simplification)
6. ✅ No telemetry, no analytics, no network calls except to user's databases
7. ⬜ Performance benchmarking (startup, memory, UI response) — manual testing needed
8. ⬜ Fuzz testing query parsers — future hardening
9. **Checkpoint: Security verified** ✅

## Phase 9: Testing + Release ✅
**Goal: Ship v1.0**

1. ✅ Unit tests: adapter factory (17 variants), query validation (7 tests), error formatting (8 tests)
2. ⬜ Integration tests per adapter (requires live databases)
3. ⬜ Cross-platform testing (macOS, Windows, Linux) — manual testing needed
4. ✅ Auto-update mechanism (tauri-plugin-updater with GitHub releases)
5. ✅ Build pipeline: CI for all 3 platforms (GitHub Actions)
6. ✅ Package: .dmg (macOS), .msi/.exe (Windows), .AppImage/.deb/.rpm (Linux)
7. **Ship v1.0** 🚀

---

## Supported Databases (17)

| Database | Adapter | Wire-Compatible With |
|----------|---------|---------------------|
| PostgreSQL | `postgresql.rs` | — |
| MySQL | `mysql.rs` | MariaDB |
| SQLite | `sqlite.rs` | — |
| SQL Server | `sqlserver.rs` | — |
| CockroachDB | `postgresql.rs` | PostgreSQL |
| ClickHouse | `clickhouse.rs` | — |
| MongoDB | `mongodb.rs` | — |
| Redis | `redis.rs` | — |
| Elasticsearch | `elasticsearch.rs` | — |
| OpenSearch | `elasticsearch.rs` | Elasticsearch |
| Cassandra | `cassandra.rs` | — |
| ScyllaDB | `cassandra.rs` | Cassandra |
| Neo4j | `neo4j.rs` | — |
| pgvector | `postgresql.rs` | PostgreSQL |
| InfluxDB | `influxdb.rs` | — |
| TimescaleDB | `postgresql.rs` | PostgreSQL |
| Kafka | `kafka.rs` | — |

**12 unique adapters** covering **17 database types**.

## Cut Databases (decision: "local-only, no login" rule)

- **Cloud-only**: Pinecone, Firestore, DynamoDB, Neptune
- **Needs dedicated UI**: Qdrant, Milvus, Weaviate, Chroma (vector search)
- **Out of scope**: etcd, Prometheus, RabbitMQ (not databases)
- **Low priority**: Solr, HBase, ArangoDB, CouchDB

## Key Technical Decisions

| Decision | Choice | Why |
|----------|--------|-----|
| Framework | Tauri 2.x | Tiny binary, Rust backend, native webview |
| Frontend | TypeScript + SolidJS | Minimal runtime, fast rendering |
| SQL driver | sqlx | Async, compile-time checked, multi-DB |
| SQL Server driver | tiberius | Native TDS protocol, async, rustls |
| Local state | SQLite (via sqlx) | Zero-config, embedded, fast |
| Credentials | OS keychain per-platform | Security requirement |
| Result rendering | Paginated batches | Memory bounded |
| Exports | Stream to file | Never buffer full dataset |

## Non-Goals (for v1)
- Cloud sync
- Collaboration features
- AI/LLM query assistance
- Mobile support
- Database administration (user management, replication config)
- Vector similarity search UI
- Time-series charting
- Graph visualization
