// Centralized error types for QueryLens.
// All adapter and command errors funnel through here for consistent frontend messaging.

use serde::Serialize;
use thiserror::Error;

#[derive(Error, Debug)]
#[allow(dead_code)]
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
            message: simplify_error(&err.to_string()),
        }
    }
}

/// Extract human-readable message from verbose driver errors.
fn simplify_error(raw: &str) -> String {
    let s = raw.to_lowercase();

    // DNS / hostname resolution
    if s.contains("lookup address") || s.contains("nodename nor servname") || s.contains("name resolution") {
        return format!("Could not resolve hostname. Check the host address and your network connection.\n\nDetail: {}", extract_address(raw));
    }
    // Connection refused
    if s.contains("connection refused") {
        return format!("Connection refused. Is the database running and accepting connections on the specified host/port?\n\nDetail: {}", extract_address(raw));
    }
    // Timeout
    if s.contains("timed out") || s.contains("timeout") || s.contains("server selection timeout") {
        return format!("Connection timed out. The server may be unreachable, behind a firewall, or the host/port is incorrect.\n\nDetail: {}", extract_address(raw));
    }
    // Auth failures
    if s.contains("authentication failed") || s.contains("password authentication") || s.contains("access denied") || s.contains("unauthorized") {
        return "Authentication failed. Check your username and password.".to_string();
    }
    // TLS / SSL
    if s.contains("ssl") || s.contains("tls") || s.contains("certificate") {
        return "TLS/SSL error. Try toggling the 'Use TLS' option, or check that the server supports TLS.".to_string();
    }
    // Database not found
    if s.contains("database") && (s.contains("does not exist") || s.contains("not found") || s.contains("unknown database")) {
        return "Database not found. Check the database name.".to_string();
    }
    // Connection reset
    if s.contains("connection reset") || s.contains("broken pipe") || s.contains("eof") {
        return "Connection was reset by the server. The server may have closed the connection or requires TLS.".to_string();
    }

    // JSON parse errors: simplify "at line X column Y" to "at line X"
    if s.contains("at line") && s.contains("column") {
        let cleaned = simplify_json_error(raw);
        return cleaned;
    }

    // Fallback: strip nested "Kind:" prefixes for readability
    let cleaned = raw
        .replace("Connection failed: Connection failed: ", "Connection failed: ")
        .replace("Kind: ", "");
    if cleaned.len() > 300 {
        format!("{}...", &cleaned[..300])
    } else {
        cleaned
    }
}

/// Simplify JSON/query parse errors: strip column info, keep line number.
fn simplify_json_error(raw: &str) -> String {
    // "Invalid document JSON: expected ident at line 6 column 18" → "Invalid JSON at line 6: expected ident"
    use std::fmt::Write;
    let mut msg = String::new();

    // Extract the error description (before "at line")
    let lower = raw.to_lowercase();
    if let Some(at_pos) = lower.find("at line") {
        let prefix = raw[..at_pos].trim().trim_end_matches(':').trim();
        let after_at = &raw[at_pos..];

        // Extract line number
        let line_num: String = after_at
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();

        // Extract the core error (e.g. "expected ident", "key must be a string")
        let core_error = prefix
            .rsplit(':')
            .next()
            .unwrap_or(prefix)
            .trim();

        if !line_num.is_empty() {
            let _ = write!(msg, "{} (line {})", core_error, line_num);
        } else {
            let _ = write!(msg, "{}", core_error);
        }
        // Capitalize first letter
        if let Some(first) = msg.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        return msg;
    }

    raw.to_string()
}

/// Try to extract host:port from error string for context.
fn extract_address(raw: &str) -> String {
    // Look for "Address: host:port" pattern
    if let Some(start) = raw.find("Address: ") {
        let rest = &raw[start + 9..];
        if let Some(end) = rest.find(',') {
            return rest[..end].to_string();
        }
    }
    String::new()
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
