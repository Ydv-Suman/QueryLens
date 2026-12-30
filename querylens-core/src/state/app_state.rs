// Local SQLite-based application state — stores connection profiles, saved queries, and history.
// All data stays on the user's machine. No cloud, no telemetry.
// Uses sqlx sqlite to avoid native library conflicts with the SQLite adapter.

use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use sqlx::Row;
use std::path::PathBuf;
use uuid::Uuid;

use crate::error::{QueryLensError, Result};
use crate::state::models::{ConnectionProfile, QueryHistoryEntry, SavedQuery};
use crate::db::types::DatabaseType;

pub struct AppState {
    pool: SqlitePool,
}

impl AppState {
    /// Open or create the local state database in the app data directory.
    pub async fn new(data_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        let db_path = data_dir.join("querylens.db");
        let url = format!("sqlite:{}?mode=rwc", db_path.display());

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        sqlx::query("PRAGMA journal_mode=WAL").execute(&pool).await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;
        sqlx::query("PRAGMA foreign_keys=ON").execute(&pool).await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        let state = Self { pool };
        state.init_tables().await?;
        Ok(state)
    }

    async fn init_tables(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS connection_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                db_type TEXT NOT NULL,
                host TEXT,
                port INTEGER,
                username TEXT,
                database_name TEXT,
                use_tls INTEGER NOT NULL DEFAULT 0,
                read_only INTEGER NOT NULL DEFAULT 0,
                timeout_ms INTEGER NOT NULL DEFAULT 10000,
                options TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )"
        ).execute(&self.pool).await.map_err(|e| QueryLensError::StateError(e.to_string()))?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS saved_queries (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                query TEXT NOT NULL,
                connection_id TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY (connection_id) REFERENCES connection_profiles(id) ON DELETE SET NULL
            )"
        ).execute(&self.pool).await.map_err(|e| QueryLensError::StateError(e.to_string()))?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS query_history (
                id TEXT PRIMARY KEY,
                connection_id TEXT NOT NULL,
                connection_name TEXT NOT NULL,
                query TEXT NOT NULL,
                execution_time_ms INTEGER NOT NULL,
                row_count INTEGER,
                error TEXT,
                executed_at TEXT NOT NULL
            )"
        ).execute(&self.pool).await.map_err(|e| QueryLensError::StateError(e.to_string()))?;

        sqlx::query("CREATE INDEX IF NOT EXISTS idx_history_executed_at ON query_history(executed_at DESC)")
            .execute(&self.pool).await.map_err(|e| QueryLensError::StateError(e.to_string()))?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_history_connection ON query_history(connection_id)")
            .execute(&self.pool).await.map_err(|e| QueryLensError::StateError(e.to_string()))?;

        Ok(())
    }

    // --- Connection Profiles ---

    pub async fn save_profile(&self, profile: &ConnectionProfile) -> Result<()> {
        self.save_profile_with_password(profile, None).await
    }

    pub async fn save_profile_with_password(&self, profile: &ConnectionProfile, password: Option<&str>) -> Result<()> {
        let mut tx = self.pool.begin().await?;

        let options_json = serde_json::to_string(&profile.options)?;
        let db_type_json = serde_json::to_string(&profile.db_type)?;
        let port = profile.port.map(|p| p as i64);

        sqlx::query(
            "INSERT INTO connection_profiles
             (id, name, db_type, host, port, username, database_name, use_tls, read_only, timeout_ms, options, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, db_type=excluded.db_type, host=excluded.host, port=excluded.port,
               username=excluded.username, database_name=excluded.database_name, use_tls=excluded.use_tls,
               read_only=excluded.read_only, timeout_ms=excluded.timeout_ms, options=excluded.options,
               updated_at=excluded.updated_at"
        )
        .bind(profile.id.to_string())
        .bind(&profile.name)
        .bind(&db_type_json)
        .bind(&profile.host)
        .bind(port)
        .bind(&profile.username)
        .bind(&profile.database)
        .bind(profile.use_tls as i32)
        .bind(profile.read_only as i32)
        .bind(profile.timeout_ms as i64)
        .bind(&options_json)
        .bind(&profile.created_at)
        .bind(&profile.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        // Roll back profile edits if the user declines the credential update.
        if let Some(password) = password.filter(|value| !value.is_empty()) {
            super::keychain::store_password(&profile.id, password)?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn get_profiles(&self) -> Result<Vec<ConnectionProfile>> {
        let rows = sqlx::query(
            "SELECT id, name, db_type, host, port, username, database_name, use_tls, read_only, timeout_ms, options, created_at, updated_at
             FROM connection_profiles ORDER BY name"
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        let profiles = rows.iter().map(|row| {
            let id_str: String = row.get("id");
            let db_type_str: String = row.get("db_type");
            let options_str: String = row.get("options");
            let port_val: Option<i64> = row.get("port");

            ConnectionProfile {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                name: row.get("name"),
                db_type: serde_json::from_str(&db_type_str).unwrap_or(DatabaseType::Postgresql),
                host: row.get("host"),
                port: port_val.map(|p| p as u16),
                username: row.get("username"),
                database: row.get("database_name"),
                use_tls: row.get::<i32, _>("use_tls") != 0,
                read_only: row.get::<i32, _>("read_only") != 0,
                timeout_ms: row.get::<i64, _>("timeout_ms") as u64,
                options: serde_json::from_str(&options_str).unwrap_or_default(),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            }
        }).collect();

        Ok(profiles)
    }

    pub async fn delete_profile(&self, id: &Uuid) -> Result<()> {
        sqlx::query("DELETE FROM connection_profiles WHERE id = $1")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;
        Ok(())
    }

    // --- Saved Queries ---

    pub async fn save_query(&self, query: &SavedQuery) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO saved_queries (id, name, query, connection_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)"
        )
        .bind(query.id.to_string())
        .bind(&query.name)
        .bind(&query.query)
        .bind(query.connection_id.map(|id| id.to_string()))
        .bind(&query.created_at)
        .bind(&query.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        Ok(())
    }

    pub async fn get_saved_queries(&self, connection_id: Option<&Uuid>) -> Result<Vec<SavedQuery>> {
        let rows = match connection_id {
            Some(id) => {
                sqlx::query(
                    "SELECT id, name, query, connection_id, created_at, updated_at FROM saved_queries
                     WHERE connection_id = $1 OR connection_id IS NULL ORDER BY name"
                )
                .bind(id.to_string())
                .fetch_all(&self.pool)
                .await
            }
            None => {
                sqlx::query(
                    "SELECT id, name, query, connection_id, created_at, updated_at FROM saved_queries ORDER BY name"
                )
                .fetch_all(&self.pool)
                .await
            }
        }.map_err(|e| QueryLensError::StateError(e.to_string()))?;

        Ok(rows.iter().map(|row| {
            let id_str: String = row.get("id");
            let conn_id_str: Option<String> = row.get("connection_id");
            SavedQuery {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                name: row.get("name"),
                query: row.get("query"),
                connection_id: conn_id_str.and_then(|s| Uuid::parse_str(&s).ok()),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            }
        }).collect())
    }

    pub async fn delete_saved_query(&self, id: &Uuid) -> Result<()> {
        sqlx::query("DELETE FROM saved_queries WHERE id = $1")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;
        Ok(())
    }

    // --- Query History ---

    pub async fn add_history(&self, entry: &QueryHistoryEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO query_history (id, connection_id, connection_name, query, execution_time_ms, row_count, error, executed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
        )
        .bind(entry.id.to_string())
        .bind(entry.connection_id.to_string())
        .bind(&entry.connection_name)
        .bind(&entry.query)
        .bind(entry.execution_time_ms as i64)
        .bind(entry.row_count.map(|c| c as i64))
        .bind(&entry.error)
        .bind(&entry.executed_at)
        .execute(&self.pool)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        // Keep history bounded
        sqlx::query(
            "DELETE FROM query_history WHERE id NOT IN (SELECT id FROM query_history ORDER BY executed_at DESC LIMIT 100)"
        )
        .execute(&self.pool)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        Ok(())
    }

    pub async fn get_history(&self, limit: usize) -> Result<Vec<QueryHistoryEntry>> {
        let rows = sqlx::query(
            "SELECT id, connection_id, connection_name, query, execution_time_ms, row_count, error, executed_at
             FROM query_history ORDER BY executed_at DESC LIMIT $1"
        )
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| QueryLensError::StateError(e.to_string()))?;

        Ok(rows.iter().map(|row| {
            let id_str: String = row.get("id");
            let conn_id_str: String = row.get("connection_id");
            QueryHistoryEntry {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                connection_id: Uuid::parse_str(&conn_id_str).unwrap_or_default(),
                connection_name: row.get("connection_name"),
                query: row.get("query"),
                execution_time_ms: row.get::<i64, _>("execution_time_ms") as u64,
                row_count: row.get::<Option<i64>, _>("row_count").map(|c| c as usize),
                error: row.get("error"),
                executed_at: row.get("executed_at"),
            }
        }).collect())
    }

    pub async fn clear_history(&self) -> Result<()> {
        sqlx::query("DELETE FROM query_history")
            .execute(&self.pool)
            .await
            .map_err(|e| QueryLensError::StateError(e.to_string()))?;
        Ok(())
    }
}
