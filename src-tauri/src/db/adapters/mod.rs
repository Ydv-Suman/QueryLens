// Database adapter factory — creates the right adapter for each database type.

pub mod postgresql;
pub mod mysql;
pub mod sqlite;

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
        other => Err(QueryLensError::UnsupportedDatabase(format!("{:?}", other))),
    }
}
