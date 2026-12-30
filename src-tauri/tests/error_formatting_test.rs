// Tests for error message simplification — verifies user-friendly error extraction
// from verbose driver error strings.

use querylens_core::error::{QueryLensError, AppError};

#[test]
fn connection_refused_simplified() {
    let err = QueryLensError::ConnectionFailed("Connection refused (os error 111)".into());
    let app_err: AppError = err.into();
    assert_eq!(app_err.code, "CONNECTION_FAILED");
    assert!(app_err.message.contains("Connection refused"));
    assert!(app_err.message.contains("running and accepting connections"));
}

#[test]
fn dns_resolution_simplified() {
    let err = QueryLensError::ConnectionFailed("lookup address: nodename nor servname provided".into());
    let app_err: AppError = err.into();
    assert!(app_err.message.contains("resolve hostname"));
}

#[test]
fn auth_failure_simplified() {
    let err = QueryLensError::ConnectionFailed("password authentication failed for user postgres".into());
    let app_err: AppError = err.into();
    assert!(app_err.message.contains("Authentication failed"));
    // Must NOT leak the username
    assert!(!app_err.message.contains("postgres"));
}

#[test]
fn tls_error_simplified() {
    let err = QueryLensError::ConnectionFailed("SSL error: certificate verify failed".into());
    let app_err: AppError = err.into();
    assert!(app_err.message.contains("TLS/SSL"));
}

#[test]
fn timeout_simplified() {
    let err = QueryLensError::ConnectionFailed("server selection timeout: timed out after 10000ms".into());
    let app_err: AppError = err.into();
    assert!(app_err.message.contains("timed out"));
}

#[test]
fn database_not_found_simplified() {
    let err = QueryLensError::ConnectionFailed("database \"nonexistent\" does not exist".into());
    let app_err: AppError = err.into();
    assert!(app_err.message.contains("Database not found"));
}

#[test]
fn error_codes_match_variants() {
    let cases: Vec<(QueryLensError, &str)> = vec![
        (QueryLensError::QueryFailed("x".into()), "QUERY_FAILED"),
        (QueryLensError::QueryCancelled, "QUERY_CANCELLED"),
        (QueryLensError::Timeout(5000), "TIMEOUT"),
        (QueryLensError::UnsupportedDatabase("x".into()), "UNSUPPORTED_DB"),
        (QueryLensError::KeychainError("x".into()), "KEYCHAIN_ERROR"),
        (QueryLensError::StateError("x".into()), "STATE_ERROR"),
    ];
    for (err, expected_code) in cases {
        let app_err: AppError = err.into();
        assert_eq!(app_err.code, expected_code);
    }
}

#[test]
fn long_errors_truncated() {
    let long_msg = "x".repeat(500);
    let err = QueryLensError::Internal(long_msg);
    let app_err: AppError = err.into();
    assert!(app_err.message.len() <= 304); // 300 + "..."
}
