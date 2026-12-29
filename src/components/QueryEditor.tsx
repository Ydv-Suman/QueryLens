// Query editor component — textarea with run/cancel/save and keyboard shortcuts.

import { createSignal, createEffect, Show } from "solid-js";
import * as api from "../api";
import { SaveQueryDialog } from "./SavedQueries";
import type { QueryResult } from "../types";

interface Props {
  connectionId: string | null;
  onResult: (result: QueryResult, query: string) => void;
  onError: (error: string) => void;
  pendingQuery?: string | null;
  onQueryConsumed?: () => void;
}

export function QueryEditor(props: Props) {
  const [query, setQuery] = createSignal("");
  const [executing, setExecuting] = createSignal(false);
  const [statusText, setStatusText] = createSignal("No connection");
  const [statusClass, setStatusClass] = createSignal("");
  const [showSaveDialog, setShowSaveDialog] = createSignal(false);

  createEffect(() => {
    if (props.connectionId) {
      setStatusText("Connected");
      setStatusClass("connected");
    } else {
      setStatusText("No connection");
      setStatusClass("");
    }
  });

  createEffect(() => {
    if (props.pendingQuery) {
      setQuery(props.pendingQuery);
      props.onQueryConsumed?.();
    }
  });

  async function runQuery() {
    if (!props.connectionId || executing()) return;
    const q = query().trim();
    if (!q) return;

    setExecuting(true);
    setStatusText("Executing...");
    setStatusClass("executing");

    try {
      const result = await api.executeQuery(props.connectionId, q);
      props.onResult(result, q);
      setStatusText(`${result.row_count} rows in ${result.execution_time_ms}ms${result.has_more ? " (more available)" : ""}`);
      setStatusClass("connected");
    } catch (e: any) {
      const msg = e.message || String(e);
      props.onError(msg);
      setStatusText("Error");
      setStatusClass("error");
    } finally {
      setExecuting(false);
    }
  }

  async function cancelCurrentQuery() {
    if (!props.connectionId) return;
    try {
      await api.cancelQuery(props.connectionId);
    } catch (e: any) {
      console.error("Cancel failed:", e);
    }
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      runQuery();
    }
    // Ctrl+S to save query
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
      <div class="editor-toolbar">
        <button
          class="btn-primary"
          onClick={runQuery}
          disabled={!props.connectionId || executing()}
        >
          Run
        </button>
        <button
          class="btn-secondary"
          onClick={cancelCurrentQuery}
          disabled={!executing()}
        >
          Cancel
        </button>
        <button
          class="btn-secondary"
          onClick={() => { if (query().trim()) setShowSaveDialog(true); }}
          disabled={!query().trim()}
        >
          Save
        </button>
        <span class={`editor-status ${statusClass()}`}>{statusText()}</span>
        <span class="editor-shortcuts">Ctrl+Enter: Run | Ctrl+S: Save</span>
      </div>
      <textarea
        class="query-textarea"
        placeholder="Enter your query here..."
        spellcheck={false}
        value={query()}
        onInput={(e) => setQuery(e.currentTarget.value)}
        onKeyDown={handleKeyDown}
      />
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
