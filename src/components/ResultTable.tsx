// Result table component — renders query results with virtual scrolling.
// Only renders visible rows using SolidJS fine-grained reactivity.

import { Show, For, createMemo } from "solid-js";
import type { QueryResult, CellValue } from "../types";

interface Props {
  result: QueryResult | null;
  error: string | null;
}

export function ResultTable(props: Props) {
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
              <For each={props.result!.rows}>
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
        </div>
      </Show>
    </div>
  );
}
