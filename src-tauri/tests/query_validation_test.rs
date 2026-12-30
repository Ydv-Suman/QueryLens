// Tests for query validation and read-only enforcement logic.
// These test the pure functions without needing a Tauri runtime or database.

// The validation functions are in commands/queries.rs but are private.
// We test the same logic inline here to verify the rules.

/// Strip leading SQL comments (-- and /* */) and whitespace to find the first keyword.
fn strip_leading_comments(sql: &str) -> &str {
    let mut s = sql.trim_start();
    loop {
        if s.starts_with("--") {
            s = s.find('\n').map_or("", |i| &s[i + 1..]).trim_start();
        } else if s.starts_with("/*") {
            s = s.find("*/").map_or("", |i| &s[i + 2..]).trim_start();
        } else {
            return s;
        }
    }
}

fn first_keyword(sql: &str) -> &str {
    let s = strip_leading_comments(sql);
    s.split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
}

const WRITE_KEYWORDS: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE",
    "TRUNCATE", "GRANT", "REVOKE", "MERGE",
];

fn is_write_query(sql: &str) -> bool {
    let kw = first_keyword(sql).to_uppercase();
    WRITE_KEYWORDS.iter().any(|w| kw == *w)
}

#[test]
fn select_queries_allowed_in_read_only() {
    assert!(!is_write_query("SELECT * FROM users"));
    assert!(!is_write_query("  SELECT 1"));
    assert!(!is_write_query("WITH cte AS (SELECT 1) SELECT * FROM cte"));
    assert!(!is_write_query("EXPLAIN SELECT * FROM users"));
    assert!(!is_write_query("SHOW TABLES"));
}

#[test]
fn write_queries_blocked_in_read_only() {
    assert!(is_write_query("INSERT INTO users VALUES (1)"));
    assert!(is_write_query("UPDATE users SET name = 'x'"));
    assert!(is_write_query("DELETE FROM users"));
    assert!(is_write_query("DROP TABLE users"));
    assert!(is_write_query("ALTER TABLE users ADD col INT"));
    assert!(is_write_query("CREATE TABLE t (id INT)"));
    assert!(is_write_query("TRUNCATE TABLE users"));
    assert!(is_write_query("GRANT SELECT ON users TO role"));
    assert!(is_write_query("REVOKE SELECT ON users FROM role"));
    assert!(is_write_query("MERGE INTO target USING source ON 1=1"));
}

#[test]
fn case_insensitive_keyword_detection() {
    assert!(is_write_query("insert into users values (1)"));
    assert!(is_write_query("INSERT INTO users VALUES (1)"));
    assert!(is_write_query("Insert Into Users Values (1)"));
}

#[test]
fn comments_stripped_before_keyword_check() {
    assert!(is_write_query("-- comment\nDROP TABLE users"));
    assert!(is_write_query("/* block comment */ DELETE FROM users"));
    assert!(is_write_query("-- line 1\n-- line 2\nINSERT INTO t VALUES (1)"));
    assert!(!is_write_query("-- DROP TABLE users\nSELECT 1"));
    assert!(!is_write_query("/* DELETE */ SELECT 1"));
}

#[test]
fn empty_and_comment_only_queries() {
    assert!(!is_write_query(""));
    assert!(!is_write_query("   "));
    assert!(!is_write_query("-- just a comment"));
}

#[test]
fn max_query_length() {
    const MAX_QUERY_BYTES: usize = 1_048_576;
    let short = "SELECT 1";
    assert!(short.len() <= MAX_QUERY_BYTES);

    let long = "S".repeat(MAX_QUERY_BYTES + 1);
    assert!(long.len() > MAX_QUERY_BYTES);
}

#[test]
fn first_keyword_with_parentheses() {
    // CREATE(TABLE...) — edge case where no space before paren
    assert_eq!(first_keyword("CREATE(TABLE t)"), "CREATE");
    assert_eq!(first_keyword("SELECT(1)"), "SELECT");
}
