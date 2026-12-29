// Query editor component — textarea with run/cancel/save and keyboard shortcuts.

import { createSignal, createEffect, Show } from "solid-js";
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

export function QueryEditor(props: Props) {
  const [query, setQuery] = createSignal("");
  const [executing, setExecuting] = createSignal(false);
  const [showSaveDialog, setShowSaveDialog] = createSignal(false);

  // Expose handle for parent to trigger execute
  props.onHandle?.({
    runQuery: () => runQuery(),
    runSave: () => { if (query().trim()) setShowSaveDialog(true); },
    isExecuting: executing,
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
