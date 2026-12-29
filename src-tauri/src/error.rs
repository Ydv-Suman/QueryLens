// Centralized error types for QueryLens.
// All adapter and command errors funnel through here for consistent frontend messaging.

use serde::Serialize;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum QueryLensError {
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),

    #[error("Query execution failed: {0}")]
    QueryFailed(String),

    #[error("Query cancelled")]
    QueryCancelled,

    #[error("Operation timed out after {0}ms")]
    Timeout(u64),

    #[error("Authentication failed: {0}")]
    AuthFailed(String),

    #[error("Database not supported: {0}")]
    UnsupportedDatabase(String),

    #[error("Keychain error: {0}")]
    KeychainError(String),

    #[error("Local state error: {0}")]
    StateError(String),

    #[error("Serialization error: {0}")]
    SerializationError(String),

    #[error("Invalid configuration: {0}")]
    ConfigError(String),

    #[error("{0}")]
    Internal(String),
}

/// Serializable error sent to frontend. Never exposes credentials.
#[derive(Serialize, Debug, Clone)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl From<QueryLensError> for AppError {
    fn from(err: QueryLensError) -> Self {
        let code = match &err {
            QueryLensError::ConnectionFailed(_) => "CONNECTION_FAILED",
            QueryLensError::QueryFailed(_) => "QUERY_FAILED",
            QueryLensError::QueryCancelled => "QUERY_CANCELLED",
            QueryLensError::Timeout(_) => "TIMEOUT",
            QueryLensError::AuthFailed(_) => "AUTH_FAILED",
            QueryLensError::UnsupportedDatabase(_) => "UNSUPPORTED_DB",
            QueryLensError::KeychainError(_) => "KEYCHAIN_ERROR",
            QueryLensError::StateError(_) => "STATE_ERROR",
            QueryLensError::SerializationError(_) => "SERIALIZATION_ERROR",
            QueryLensError::ConfigError(_) => "CONFIG_ERROR",
            QueryLensError::Internal(_) => "INTERNAL_ERROR",
        };
        AppError {
            code: code.to_string(),
            message: err.to_string(),
        }
    }
}

impl From<sqlx::Error> for QueryLensError {
    fn from(err: sqlx::Error) -> Self {
        QueryLensError::QueryFailed(err.to_string())
    }
}

impl From<serde_json::Error> for QueryLensError {
    fn from(err: serde_json::Error) -> Self {
        QueryLensError::SerializationError(err.to_string())
    }
}

impl From<keyring::Error> for QueryLensError {
    fn from(err: keyring::Error) -> Self {
        QueryLensError::KeychainError(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, QueryLensError>;
