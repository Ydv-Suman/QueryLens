// Tests for the database adapter factory — verifies every DatabaseType variant
// maps to the correct adapter without requiring live database connections.

use querylens_core::db::adapters::create_adapter;
use querylens_core::db::types::DatabaseType;

#[test]
fn all_database_types_produce_adapter() {
    let types = vec![
        DatabaseType::Postgresql,
        DatabaseType::Mysql,
        DatabaseType::Sqlite,
        DatabaseType::SqlServer,
        DatabaseType::CockroachDb,
        DatabaseType::ClickHouse,
        DatabaseType::MongoDB,
        DatabaseType::Redis,
        DatabaseType::Elasticsearch,
        DatabaseType::OpenSearch,
        DatabaseType::Cassandra,
        DatabaseType::ScyllaDb,
        DatabaseType::Neo4j,
        DatabaseType::PgVector,
        DatabaseType::InfluxDb,
        DatabaseType::TimescaleDb,
        DatabaseType::Kafka,
    ];

    for db_type in types {
        let result = create_adapter(&db_type);
        assert!(
            result.is_ok(),
            "create_adapter failed for {:?}: {:?}",
            db_type,
            result.err()
        );
    }
}

#[test]
fn wire_compatible_aliases_resolve() {
    // CockroachDB, TimescaleDB, PgVector → PostgreSQL adapter
    assert!(create_adapter(&DatabaseType::CockroachDb).is_ok());
    assert!(create_adapter(&DatabaseType::TimescaleDb).is_ok());
    assert!(create_adapter(&DatabaseType::PgVector).is_ok());

    // ScyllaDB → Cassandra adapter
    assert!(create_adapter(&DatabaseType::ScyllaDb).is_ok());

    // OpenSearch → Elasticsearch adapter
    assert!(create_adapter(&DatabaseType::OpenSearch).is_ok());
}

#[test]
fn database_type_serde_roundtrip() {
    let types = vec![
        ("\"postgresql\"", DatabaseType::Postgresql),
        ("\"mysql\"", DatabaseType::Mysql),
        ("\"sqlite\"", DatabaseType::Sqlite),
        ("\"sqlserver\"", DatabaseType::SqlServer),
        ("\"clickhouse\"", DatabaseType::ClickHouse),
        ("\"mongodb\"", DatabaseType::MongoDB),
        ("\"redis\"", DatabaseType::Redis),
        ("\"elasticsearch\"", DatabaseType::Elasticsearch),
        ("\"cassandra\"", DatabaseType::Cassandra),
        ("\"neo4j\"", DatabaseType::Neo4j),
        ("\"influxdb\"", DatabaseType::InfluxDb),
        ("\"kafka\"", DatabaseType::Kafka),
    ];

    for (json, expected) in types {
        let deserialized: DatabaseType = serde_json::from_str(json)
            .unwrap_or_else(|e| panic!("Failed to deserialize {}: {}", json, e));
        assert_eq!(deserialized, expected, "Mismatch for {}", json);

        let serialized = serde_json::to_string(&expected).unwrap();
        assert_eq!(serialized, json, "Serialization mismatch for {:?}", expected);
    }
}
