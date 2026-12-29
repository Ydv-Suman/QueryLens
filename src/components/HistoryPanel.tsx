// Query history panel — shows recent query executions with timing and status.

import { createResource, For, Show } from "solid-js";
import { confirm } from "@tauri-apps/plugin-dialog";
import * as api from "../api";
import type { QueryHistoryEntry } from "../types";

interface Props {
  visible: boolean;
  onSelectQuery: (query: string) => void;
}

export function HistoryPanel(props: Props) {
  const [history, { refetch }] = createResource(
    () => props.visible,
    async (visible) => {
      if (!visible) return [];
      return api.getQueryHistory(200);
    }
  );

  async function clearAll() {
    const yes = await confirm("Clear all query history?", { title: "QueryLens", kind: "warning" });
    if (!yes) return;
    await api.clearQueryHistory();
    refetch();
  }

  function formatTime(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  }

  function formatDate(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleDateString([], { month: "short", day: "numeric" });
  }

  return (
    <Show when={props.visible}>
      <div class="history-panel">
        <div class="history-header">
          <span class="section-label">History</span>
          <button class="btn-icon" onClick={clearAll} title="Clear History">&times;</button>
        </div>
        <div class="history-list">
          <For each={history() || []} fallback={<p class="empty-state">No history yet</p>}>
            {(entry) => (
              <div
                class={`history-item ${entry.error ? "history-error" : ""}`}
                onClick={() => props.onSelectQuery(entry.query)}
                title={entry.query}
              >
                <div class="history-query">{entry.query.substring(0, 80)}{entry.query.length > 80 ? "..." : ""}</div>
                <div class="history-meta">
                  <span>{entry.connection_name}</span>
                  <span>{entry.execution_time_ms}ms</span>
                  <span>{entry.row_count != null ? `${entry.row_count} rows` : ""}</span>
                  <span>{formatDate(entry.executed_at)} {formatTime(entry.executed_at)}</span>
                </div>
                <Show when={entry.error}>
                  <div class="history-error-msg">{entry.error}</div>
                </Show>
              </div>
            )}
          </For>
        </div>
      </div>
    </Show>
  );
}
