// Result table component — renders query results.
// Includes export button for CSV/JSON using native file dialog.

import { Show, For, createSignal } from "solid-js";
import { save } from "@tauri-apps/plugin-dialog";
import * as api from "../api";
import type { QueryResult, CellValue } from "../types";
import { showAlert } from "./AlertDialog";

interface Props {
  result: QueryResult | null;
  error: string | null;
  connectionId?: string | null;
  currentQuery?: string;
}

function formatDmlMessage(query: string, affected: number, ms: number): string {
  const trimmed = query.trim();
  const firstWord = trimmed.split(/\s+/)[0]?.toUpperCase() || "";
  const tableName = extractTableName(trimmed, firstWord);
  const rowLabel = affected === 1 ? "row" : "rows";

  switch (firstWord) {
    case "INSERT":
      return `Query executed. Inserted ${affected} ${rowLabel} into ${tableName}. (${ms}ms)`;
    case "UPDATE":
      return `Query executed. Updated ${affected} ${rowLabel} in ${tableName}. (${ms}ms)`;
    case "DELETE":
      return `Query executed. Deleted ${affected} ${rowLabel} from ${tableName}. (${ms}ms)`;
    case "CREATE":
      return `Query executed. Created ${extractObjectDesc(trimmed)}. (${ms}ms)`;
    case "DROP":
      return `Query executed. Dropped ${extractObjectDesc(trimmed)}. (${ms}ms)`;
    case "ALTER":
      return `Query executed. Altered ${extractObjectDesc(trimmed)}. (${ms}ms)`;
    case "TRUNCATE":
      return `Query executed. Truncated ${tableName}. (${ms}ms)`;
    default:
      return `Query executed. ${affected} ${rowLabel} affected. (${ms}ms)`;
  }
}

function extractTableName(query: string, action: string): string {
  const upper = query.toUpperCase();
  let match: RegExpMatchArray | null;
  if (action === "INSERT") {
    match = query.match(/INTO\s+["`]?(\w+)["`]?/i);
  } else if (action === "UPDATE") {
    match = query.match(/UPDATE\s+["`]?(\w+)["`]?/i);
  } else if (action === "DELETE") {
    match = query.match(/FROM\s+["`]?(\w+)["`]?/i);
  } else if (action === "TRUNCATE") {
    match = query.match(/TRUNCATE\s+(?:TABLE\s+)?["`]?(\w+)["`]?/i);
  } else {
    match = null;
  }
  return match?.[1] || "table";
}

function extractObjectDesc(query: string): string {
  const match = query.match(/(?:CREATE|DROP|ALTER)\s+(TABLE|INDEX|VIEW|SCHEMA|DATABASE|SEQUENCE|TYPE|FUNCTION|TRIGGER)\s+(?:IF\s+(?:NOT\s+)?EXISTS\s+)?["`]?(\w+)["`]?/i);
  if (match) return `${match[1].toLowerCase()} "${match[2]}"`;
  return "object";
}

export function ResultTable(props: Props) {
  const [loading, setLoading] = createSignal(false);
  const [allRows, setAllRows] = createSignal<CellValue[][]>([]);
  const [offset, setOffset] = createSignal(0);
  const [hasMore, setHasMore] = createSignal(false);

  // Track when result changes to reset pagination
  let lastResult: QueryResult | null = null;
  function getRows() {
    if (props.result !== lastResult) {
      lastResult = props.result;
      setAllRows(props.result?.rows || []);
      setOffset(props.result?.row_count || 0);
      setHasMore(props.result?.has_more || false);
    }
    return allRows();
  }

  async function loadMore() {
    if (!props.connectionId || !props.currentQuery || loading()) return;
    setLoading(true);
    try {
      const result = await api.executeQuery(props.connectionId, props.currentQuery, 500, offset());
      setAllRows((prev) => [...prev, ...result.rows]);
      setOffset((prev) => prev + result.row_count);
      setHasMore(result.has_more);
    } catch (e: any) {
      console.error("Load more failed:", e);
    } finally {
      setLoading(false);
    }
  }
  function startColResize(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    const handle = e.currentTarget as HTMLElement;
    const th = handle.closest("th") as HTMLElement;
    if (!th) return;
    const startX = e.clientX;
    const startWidth = th.offsetWidth;
    handle.classList.add("active");

    function onMove(ev: MouseEvent) {
      const newWidth = Math.max(40, startWidth + (ev.clientX - startX));
      th.style.width = `${newWidth}px`;
      th.style.minWidth = `${newWidth}px`;
    }

    function onUp() {
      handle.classList.remove("active");
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
    }

    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }

  function unwrapCellValue(cell: CellValue): unknown {
    if (cell.type === "Null") return null;
    if (cell.type === "Array") return (cell.value as CellValue[]).map(unwrapCellValue);
    if (cell.type === "Json") return cell.value;
    return cell.value;
  }

  function renderCell(cell: CellValue): string {
    if (cell.type === "Null") return '<span class="null-value">NULL</span>';
    if (cell.type === "Bool") return String(cell.value);
    if (cell.type === "Json") return `<span class="json-value">${escapeHtml(JSON.stringify(cell.value, null, 2))}</span>`;
    if (cell.type === "Bytes") return `<span class="bytes-value">[${(cell.value as number[]).length} bytes]</span>`;
    if (cell.type === "Array") {
      const unwrapped = (cell.value as CellValue[]).map(unwrapCellValue);
      return `<span class="array-value">${escapeHtml(JSON.stringify(unwrapped))}</span>`;
    }
    return escapeHtml(String(cell.value));
  }

  function escapeHtml(str: string): string {
    return str.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  async function exportCsv() {
    if (!props.connectionId || !props.currentQuery) return;
    const path = await save({
      defaultPath: "export.csv",
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!path) return;
    try {
      const rows = await api.exportToCsv(props.connectionId, props.currentQuery, path);
      showAlert(`Exported ${rows} rows to CSV`, "success");
    } catch (e: any) {
      showAlert(`Export failed: ${e.message || e}`, "error");
    }
  }

  async function exportJson() {
    if (!props.connectionId || !props.currentQuery) return;
    const path = await save({
      defaultPath: "export.json",
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;
    try {
      const rows = await api.exportToJson(props.connectionId, props.currentQuery, path);
      showAlert(`Exported ${rows} rows to JSON`, "success");
    } catch (e: any) {
      showAlert(`Export failed: ${e.message || e}`, "error");
    }
  }

  return (
    <div id="results">
      <Show when={props.error}>
        <div class="result-error">
          <span class="error-icon">!</span>
          <pre>{props.error}</pre>
        </div>
      </Show>

      <Show when={!props.error && !props.result}>
        <div class="result-empty">
          <p>Run a query to see results</p>
        </div>
      </Show>

      <Show when={props.result && props.result.columns.length === 0 && props.result.affected_rows != null}>
        <div class="result-info">
          <p>{formatDmlMessage(props.currentQuery || "", props.result!.affected_rows!, props.result!.execution_time_ms)}</p>
        </div>
      </Show>

      <Show when={props.result && props.result.columns.length === 0 && props.result.affected_rows == null}>
        <div class="result-info">
          <p>Query returned 0 rows. ({props.result!.execution_time_ms}ms)</p>
        </div>
      </Show>

      <Show when={props.result && props.result.columns.length > 0}>
        <div class="result-toolbar">
          <span class="result-count">
            {getRows().length} rows ({props.result!.execution_time_ms}ms)
            {hasMore() ? " — more available" : ""}
          </span>
          <div class="result-actions">
            <button class="btn-secondary btn-sm" onClick={exportCsv}>Export CSV</button>
            <button class="btn-secondary btn-sm" onClick={exportJson}>Export JSON</button>
          </div>
        </div>
        <div class="result-table-wrapper">
          <table class="result-table">
            <thead>
              <tr>
                <For each={props.result!.columns}>
                  {(col) => (
                    <th title={col.data_type}>
                      <div class="th-content">
                        <span>{col.name}</span>
                        <div class="col-resize" onMouseDown={(e) => startColResize(e)} />
                      </div>
                    </th>
                  )}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={getRows()}>
                {(row) => (
                  <tr>
                    <For each={row}>
                      {(cell) => <td innerHTML={renderCell(cell)} />}
                    </For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <Show when={hasMore()}>
            <div class="load-more">
              <button class="btn-secondary" onClick={loadMore} disabled={loading()}>
                {loading() ? "Loading..." : "Load More Rows"}
              </button>
            </div>
          </Show>
        </div>
      </Show>
    </div>
  );
}
