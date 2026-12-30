// Database adapter factory — creates the right adapter for each database type.

pub mod postgresql;
pub mod mysql;
pub mod sqlite;
pub mod mongodb;
pub mod redis;
pub mod elasticsearch;
#[allow(deprecated)]
pub mod cassandra;
pub mod neo4j;
pub mod clickhouse;
pub mod influxdb;
pub mod kafka;
pub mod sqlserver;

use crate::db::adapter::DatabaseAdapter;
use crate::db::types::DatabaseType;
use crate::error::{QueryLensError, Result};

/// Create an adapter instance for the given database type.
pub fn create_adapter(db_type: &DatabaseType) -> Result<Box<dyn DatabaseAdapter>> {
    match db_type {
        DatabaseType::Postgresql | DatabaseType::CockroachDb | DatabaseType::TimescaleDb | DatabaseType::PgVector => {
            Ok(Box::new(postgresql::PostgresAdapter::new()))
        }
        DatabaseType::Mysql => {
            Ok(Box::new(mysql::MysqlAdapter::new()))
        }
        DatabaseType::Sqlite => {
            Ok(Box::new(sqlite::SqliteAdapter::new()))
        }
        DatabaseType::MongoDB => {
            Ok(Box::new(mongodb::MongoDbAdapter::new()))
        }
        DatabaseType::Redis => {
            Ok(Box::new(redis::RedisAdapter::new()))
        }
        DatabaseType::Elasticsearch | DatabaseType::OpenSearch => {
            Ok(Box::new(elasticsearch::ElasticsearchAdapter::new()))
        }
        DatabaseType::Cassandra | DatabaseType::ScyllaDb => {
            Ok(Box::new(cassandra::CassandraAdapter::new()))
        }
        DatabaseType::Neo4j => {
            Ok(Box::new(neo4j::Neo4jAdapter::new()))
        }
        DatabaseType::ClickHouse => {
            Ok(Box::new(clickhouse::ClickHouseAdapter::new()))
        }
        DatabaseType::InfluxDb => {
            Ok(Box::new(influxdb::InfluxDbAdapter::new()))
        }
        DatabaseType::Kafka => {
            Ok(Box::new(kafka::KafkaAdapter::new()))
        }
        DatabaseType::SqlServer => {
            Ok(Box::new(sqlserver::SqlServerAdapter::new()))
        }
        // All current variants covered above. This arm catches future additions.
        #[allow(unreachable_patterns)]
        other => Err(QueryLensError::UnsupportedDatabase(format!("{:?}", other))),
    }
}

// Form values are decoded. Escape them once when constructing a driver URL.
fn encode_component(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
