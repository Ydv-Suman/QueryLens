// Result table component — renders query results.
// Includes export button for CSV/JSON using native file dialog.

import { Show, For, createSignal } from "solid-js";
import { save } from "@tauri-apps/plugin-dialog";
import * as api from "../api";
import type { QueryResult, CellValue } from "../types";

interface Props {
  result: QueryResult | null;
  error: string | null;
  connectionId?: string | null;
  currentQuery?: string;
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
  function renderCell(cell: CellValue): string {
    if (cell.type === "Null") return '<span class="null-value">NULL</span>';
    if (cell.type === "Bool") return String(cell.value);
    if (cell.type === "Json") return `<span class="json-value">${escapeHtml(JSON.stringify(cell.value))}</span>`;
    if (cell.type === "Bytes") return `<span class="bytes-value">[${(cell.value as number[]).length} bytes]</span>`;
    if (cell.type === "Array") return `<span class="array-value">${escapeHtml(JSON.stringify(cell.value))}</span>`;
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
      alert(`Exported ${rows} rows to CSV`);
    } catch (e: any) {
      alert(`Export failed: ${e.message || e}`);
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
      alert(`Exported ${rows} rows to JSON`);
    } catch (e: any) {
      alert(`Export failed: ${e.message || e}`);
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
          <p>Query executed. {props.result!.affected_rows} rows affected. ({props.result!.execution_time_ms}ms)</p>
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
                <th class="row-num">#</th>
                <For each={props.result!.columns}>
                  {(col) => <th title={col.data_type}>{col.name}</th>}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={getRows()}>
                {(row, i) => (
                  <tr>
                    <td class="row-num">{i() + 1}</td>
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
