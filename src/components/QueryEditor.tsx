// Query editor component — textarea with syntax highlighting overlay and keyboard shortcuts.
// Supports per-dialect keyword highlighting and DDL confirmation dialogs.

import { createSignal, createEffect, createMemo, Show } from "solid-js";
import * as api from "../api";
import { SaveQueryDialog } from "./SavedQueries";
import type { QueryResult } from "../types";

export interface EditorHandle {
  runQuery: () => void;
  runSave: () => void;
  isExecuting: () => boolean;
}

interface Props {
  connectionId: string | null;
  dbType?: string | null;
  onResult: (result: QueryResult, query: string) => void;
  onError: (error: string) => void;
  onExecutingChange?: (executing: boolean) => void;
  pendingQuery?: string | null;
  onQueryConsumed?: () => void;
  onHandle?: (handle: EditorHandle) => void;
}

// --- Dialect-aware keyword sets ---

const SQL_KEYWORDS_BASE = new Set([
  "SELECT", "FROM", "WHERE", "INSERT", "INTO", "VALUES", "UPDATE", "SET",
  "DELETE", "CREATE", "DROP", "ALTER", "TABLE", "INDEX", "VIEW", "DATABASE",
  "SCHEMA", "JOIN", "INNER", "LEFT", "RIGHT", "OUTER", "FULL", "CROSS",
  "ON", "AND", "OR", "NOT", "IN", "EXISTS", "BETWEEN", "LIKE", "IS",
  "NULL", "AS", "ORDER", "BY", "GROUP", "HAVING", "LIMIT", "OFFSET",
  "UNION", "ALL", "DISTINCT", "COUNT", "SUM", "AVG", "MIN", "MAX",
  "CASE", "WHEN", "THEN", "ELSE", "END", "IF", "BEGIN", "COMMIT",
  "ROLLBACK", "TRANSACTION", "GRANT", "REVOKE", "TRUNCATE", "EXPLAIN",
  "WITH", "RECURSIVE", "PRIMARY", "KEY", "FOREIGN", "REFERENCES",
  "CONSTRAINT", "DEFAULT", "CHECK", "UNIQUE", "CASCADE", "RESTRICT",
  "ASC", "DESC", "RETURNING", "USING", "EXCEPT", "INTERSECT",
  "TRUE", "FALSE", "ADD", "COLUMN", "RENAME", "TO", "TYPE",
  "SHOW", "DESCRIBE", "USE", "PRAGMA",
]);

const MONGODB_KEYWORDS = new Set([
  "FIND", "AGGREGATE", "INSERTONE", "INSERTMANY", "UPDATEMANY", "UPDATEONE",
  "DELETEMANY", "DELETEONE", "REPLACEONE", "COUNTDOCUMENTS", "DISTINCT",
  "$MATCH", "$GROUP", "$PROJECT", "$SORT", "$LIMIT", "$SKIP", "$UNWIND",
  "$LOOKUP", "$ADDFIELDS", "$SET", "$REPLACEROOT", "$MERGE", "$OUT",
  "$FACET", "$BUCKET", "$GRAPHLOOKUP", "$SAMPLE", "$COUNT",
  "DB", "COLLECTION", "FIND", "AGGREGATE", "MATCH", "PROJECT", "SORT", "SKIP",
]);

const REDIS_KEYWORDS = new Set([
  "GET", "SET", "DEL", "HGET", "HSET", "HGETALL", "HDEL", "HEXISTS",
  "LPUSH", "RPUSH", "LPOP", "RPOP", "LRANGE", "LLEN",
  "SADD", "SREM", "SMEMBERS", "SISMEMBER", "SCARD",
  "ZADD", "ZREM", "ZRANGE", "ZRANGEBYSCORE", "ZSCORE", "ZCARD",
  "EXPIRE", "TTL", "PTTL", "PERSIST", "KEYS", "SCAN", "TYPE", "EXISTS",
  "INCR", "DECR", "INCRBY", "DECRBY", "APPEND", "STRLEN",
  "MGET", "MSET", "SETNX", "SETEX", "PSETEX",
  "SUBSCRIBE", "PUBLISH", "UNSUBSCRIBE",
  "MULTI", "EXEC", "DISCARD", "WATCH",
  "INFO", "DBSIZE", "FLUSHDB", "FLUSHALL", "SELECT", "PING",
]);

const ELASTICSEARCH_KEYWORDS = new Set([
  "QUERY", "BOOL", "MUST", "SHOULD", "MUST_NOT", "FILTER",
  "MATCH", "MATCH_ALL", "MATCH_PHRASE", "MULTI_MATCH",
  "TERM", "TERMS", "RANGE", "EXISTS", "PREFIX", "WILDCARD", "REGEXP", "FUZZY",
  "AGGS", "AGGREGATIONS", "AVG", "SUM", "MIN", "MAX", "CARDINALITY",
  "TERMS", "HISTOGRAM", "DATE_HISTOGRAM", "NESTED", "REVERSE_NESTED",
  "SOURCE", "_SOURCE", "SIZE", "FROM", "SORT", "HIGHLIGHT",
  "INDEX", "TYPE", "MAPPINGS", "SETTINGS", "ANALYZER",
  "SEARCH", "SCROLL", "BULK", "REINDEX",
]);

const NEO4J_KEYWORDS = new Set([
  "MATCH", "WHERE", "RETURN", "CREATE", "MERGE", "DELETE", "DETACH",
  "SET", "REMOVE", "WITH", "OPTIONAL", "UNWIND", "FOREACH",
  "CALL", "YIELD", "ORDER", "BY", "SKIP", "LIMIT",
  "UNION", "ALL", "AS", "DISTINCT", "CASE", "WHEN", "THEN", "ELSE", "END",
  "AND", "OR", "NOT", "IN", "STARTS", "ENDS", "CONTAINS",
  "IS", "NULL", "TRUE", "FALSE",
  "ON", "CREATE", "MATCH", "SET",
  "CONSTRAINT", "INDEX", "DROP", "EXISTS", "UNIQUE",
  "LOAD", "CSV", "HEADERS", "FIELDTERMINATOR",
  "USING", "SCAN", "JOIN",
  "PROFILE", "EXPLAIN",
]);

const CASSANDRA_EXTRA = new Set([
  "KEYSPACE", "COLUMNFAMILY", "CLUSTERING", "COMPACT", "STORAGE",
  "ALLOW", "FILTERING", "TTL", "WRITETIME", "TOKEN",
  "MATERIALIZED", "COUNTER", "FROZEN", "TUPLE", "UDT",
  "BATCH", "APPLY", "UNLOGGED", "LOGGED",
  "IF", "NOT", "EXISTS",
]);

const INFLUXDB_KEYWORDS = new Set([
  "SELECT", "FROM", "WHERE", "GROUP", "BY", "FILL", "INTO",
  "MEASUREMENT", "RETENTION", "POLICY", "CONTINUOUS", "QUERY",
  "CREATE", "DROP", "ALTER", "SHOW", "DATABASES", "MEASUREMENTS",
  "TAG", "FIELD", "KEYS", "VALUES", "SERIES",
  "LIMIT", "OFFSET", "ORDER", "ASC", "DESC",
  "DURATION", "REPLICATION", "SHARD", "DEFAULT",
  "AND", "OR", "NOT", "TRUE", "FALSE", "NULL",
  "TIME", "NOW", "MEAN", "SUM", "COUNT", "MIN", "MAX",
  "FIRST", "LAST", "SPREAD", "STDDEV", "MEDIAN", "MODE",
  "DERIVATIVE", "NON_NEGATIVE_DERIVATIVE", "DIFFERENCE",
  "ELAPSED", "MOVING_AVERAGE", "CUMULATIVE_SUM",
  "INTEGRAL", "PERCENTILE", "TOP", "BOTTOM", "SAMPLE",
]);

// Databases that use SQL-based keywords
const SQL_DIALECTS = new Set([
  "postgresql", "mysql", "sqlite", "sqlserver", "clickhouse",
  "cockroachdb", "timescaledb", "pgvector",
]);

/** Build the keyword set for a given database type. */
function keywordsForDialect(dbType: string | null | undefined): Set<string> {
  if (!dbType) return SQL_KEYWORDS_BASE;
  if (SQL_DIALECTS.has(dbType)) return SQL_KEYWORDS_BASE;
  if (dbType === "mongodb") return MONGODB_KEYWORDS;
  if (dbType === "redis") return REDIS_KEYWORDS;
  if (dbType === "elasticsearch" || dbType === "opensearch") return ELASTICSEARCH_KEYWORDS;
  if (dbType === "neo4j") return NEO4J_KEYWORDS;
  if (dbType === "cassandra" || dbType === "scylladb") {
    return new Set([...SQL_KEYWORDS_BASE, ...CASSANDRA_EXTRA]);
  }
  if (dbType === "influxdb") return INFLUXDB_KEYWORDS;
  // kafka and others — fall back to SQL
  return SQL_KEYWORDS_BASE;
}

const SQL_TYPES = new Set([
  "INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "FLOAT", "DOUBLE",
  "DECIMAL", "NUMERIC", "REAL", "BOOLEAN", "BOOL", "VARCHAR", "CHAR",
  "TEXT", "BLOB", "DATE", "TIME", "TIMESTAMP", "DATETIME", "JSON",
  "JSONB", "UUID", "SERIAL", "BIGSERIAL", "BYTEA", "ARRAY",
]);

const SQL_FUNCTIONS = new Set([
  "NOW", "CURRENT_TIMESTAMP", "CURRENT_DATE", "CURRENT_TIME",
  "COALESCE", "NULLIF", "CAST", "CONVERT", "CONCAT", "LENGTH",
  "SUBSTRING", "TRIM", "UPPER", "LOWER", "REPLACE", "ROUND",
  "FLOOR", "CEIL", "ABS", "MOD", "POWER", "EXTRACT",
]);

/** DDL/DML keywords that trigger a confirmation dialog before execution. */
const DDL_KEYWORDS = new Set(["CREATE", "ALTER", "DROP", "TRUNCATE"]);

function highlightSQL(text: string, keywords: Set<string>): string {
  const escaped = text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");

  return escaped.replace(
    /('(?:[^'\\]|\\.)*')|("(?:[^"\\]|\\.)*")|(--[^\n]*)|(\b\d+(?:\.\d+)?\b)|([$]?[A-Za-z_]\w*\b)/g,
    (match, str1, str2, comment, number, word) => {
      if (str1 || str2) return `<span class="hl-string">${match}</span>`;
      if (comment) return `<span class="hl-comment">${match}</span>`;
      if (number) return `<span class="hl-number">${match}</span>`;
      if (word) {
        const upper = word.toUpperCase();
        if (keywords.has(upper)) return `<span class="hl-keyword">${match}</span>`;
        if (SQL_TYPES.has(upper)) return `<span class="hl-type">${match}</span>`;
        if (SQL_FUNCTIONS.has(upper)) return `<span class="hl-function">${match}</span>`;
      }
      return match;
    }
  );
}

export function QueryEditor(props: Props) {
  const [query, setQuery] = createSignal("");
  const [executing, setExecuting] = createSignal(false);
  const [showSaveDialog, setShowSaveDialog] = createSignal(false);
  const [confirmSql, setConfirmSql] = createSignal<string | null>(null);
  let textareaRef: HTMLTextAreaElement | undefined;
  let highlightRef: HTMLPreElement | undefined;

  props.onHandle?.({
    runQuery: () => runQuery(),
    runSave: () => { if (query().trim()) setShowSaveDialog(true); },
    isExecuting: executing,
  });

  const keywords = createMemo(() => keywordsForDialect(props.dbType));
  const highlighted = createMemo(() => highlightSQL(query(), keywords()) + "\n");
  const lineCount = createMemo(() => query().split("\n").length);
  const lineNumbers = createMemo(() =>
    Array.from({ length: lineCount() }, (_, i) => i + 1).join("\n")
  );

  createEffect(() => {
    if (props.pendingQuery) {
      setQuery(props.pendingQuery);
      props.onQueryConsumed?.();
    }
  });

  let gutterRef: HTMLDivElement | undefined;

  function syncScroll() {
    if (textareaRef && highlightRef) {
      highlightRef.scrollTop = textareaRef.scrollTop;
      highlightRef.scrollLeft = textareaRef.scrollLeft;
    }
    if (textareaRef && gutterRef) {
      gutterRef.scrollTop = textareaRef.scrollTop;
    }
  }

  async function runQuery() {
    if (!props.connectionId || executing()) return;
    const q = query().trim();
    if (!q) return;

    // DDL confirmation: strip comments, check first keyword
    const firstWord = q.replace(/^(--[^\n]*\n|\/\*[\s\S]*?\*\/|\s)*/g, "")
      .split(/[\s(]/)[0]?.toUpperCase() ?? "";
    if (DDL_KEYWORDS.has(firstWord)) {
      setConfirmSql(q);
      return;
    }

    await doExecute(q);
  }

  async function doExecute(q: string) {
    if (!props.connectionId) return;
    setExecuting(true);
    props.onExecutingChange?.(true);
    try {
      const result = await api.executeQuery(props.connectionId, q);
      props.onResult(result, q);
    } catch (e: any) {
      const msg = e.message || String(e);
      props.onError(msg);
    } finally {
      setExecuting(false);
      props.onExecutingChange?.(false);
    }
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      runQuery();
    }
    if ((e.ctrlKey || e.metaKey) && e.key === "s") {
      e.preventDefault();
      if (query().trim()) setShowSaveDialog(true);
    }
    if (e.key === "Tab") {
      e.preventDefault();
      const target = e.currentTarget as HTMLTextAreaElement;
      const start = target.selectionStart;
      const end = target.selectionEnd;
      const val = query();
      setQuery(val.substring(0, start) + "  " + val.substring(end));
      requestAnimationFrame(() => {
        target.selectionStart = target.selectionEnd = start + 2;
      });
    }
  }

  return (
    <div id="editor">
      <div class="editor-highlight-wrapper">
        <div ref={gutterRef} class="editor-line-numbers" aria-hidden="true">
          <pre>{lineNumbers()}</pre>
        </div>
        <pre
          ref={highlightRef}
          class="editor-highlight"
          aria-hidden="true"
          innerHTML={highlighted()}
        />
        <textarea
          ref={textareaRef}
          class="query-textarea"
          placeholder="Enter your query here..."
          spellcheck={false}
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
          onKeyDown={handleKeyDown}
          onScroll={syncScroll}
        />
      </div>
      <Show when={showSaveDialog()}>
        <SaveQueryDialog
          query={query()}
          connectionId={props.connectionId}
          onClose={() => setShowSaveDialog(false)}
          onSaved={() => {}}
        />
      </Show>
      <Show when={confirmSql()}>
        <div class="modal-overlay" onClick={(e) => { if (e.target === e.currentTarget) setConfirmSql(null); }}>
          <div class="alert-dialog" style={{ "border-top": "3px solid #f59e0b", "max-width": "560px" }}>
            <h4 class="alert-title" style={{ color: "#f59e0b" }}>Confirm Execution</h4>
            <p class="alert-message">You are about to run a destructive statement:</p>
            <pre class="confirm-sql-preview">{confirmSql()}</pre>
            <div class="alert-actions">
              <button class="btn-secondary" onClick={() => setConfirmSql(null)}>Cancel</button>
              <button class="btn-primary" onClick={() => { const sql = confirmSql()!; setConfirmSql(null); doExecute(sql); }}>
                Execute
              </button>
            </div>
          </div>
        </div>
      </Show>
    </div>
  );
}
