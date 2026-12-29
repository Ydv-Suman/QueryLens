// Query editor component — textarea with syntax highlighting overlay and keyboard shortcuts.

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
  onResult: (result: QueryResult, query: string) => void;
  onError: (error: string) => void;
  pendingQuery?: string | null;
  onQueryConsumed?: () => void;
  onHandle?: (handle: EditorHandle) => void;
}

// SQL keywords to highlight
const SQL_KEYWORDS = new Set([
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
  // MongoDB/NoSQL
  "FIND", "AGGREGATE", "MATCH", "PROJECT", "SORT", "SKIP",
  // Redis
  "GET", "SET", "DEL", "KEYS", "HGET", "HSET", "HGETALL", "LPUSH", "RPUSH",
  "LRANGE", "SADD", "SMEMBERS", "EXPIRE", "TTL", "INCR", "DECR",
]);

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

function highlightSQL(text: string): string {
  // Escape HTML first
  const escaped = text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");

  // Tokenize and highlight
  return escaped.replace(
    /('(?:[^'\\]|\\.)*')|("(?:[^"\\]|\\.)*")|(--[^\n]*)|(\b\d+(?:\.\d+)?\b)|(\b[A-Za-z_]\w*\b)/g,
    (match, str1, str2, comment, number, word) => {
      if (str1 || str2) return `<span class="hl-string">${match}</span>`;
      if (comment) return `<span class="hl-comment">${match}</span>`;
      if (number) return `<span class="hl-number">${match}</span>`;
      if (word) {
        const upper = word.toUpperCase();
        if (SQL_KEYWORDS.has(upper)) return `<span class="hl-keyword">${match}</span>`;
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
  let textareaRef: HTMLTextAreaElement | undefined;
  let highlightRef: HTMLPreElement | undefined;

  props.onHandle?.({
    runQuery: () => runQuery(),
    runSave: () => { if (query().trim()) setShowSaveDialog(true); },
    isExecuting: executing,
  });

  const highlighted = createMemo(() => highlightSQL(query()) + "\n");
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

    setExecuting(true);
    try {
      const result = await api.executeQuery(props.connectionId, q);
      props.onResult(result, q);
    } catch (e: any) {
      const msg = e.message || String(e);
      props.onError(msg);
    } finally {
      setExecuting(false);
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
    </div>
  );
}
