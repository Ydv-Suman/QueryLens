// Multi-tab query editor — each tab has its own query and result state.
// Includes draggable divider bar with Execute Query button between editor and results.

import { createSignal, For, Show } from "solid-js";
import { QueryEditor } from "./QueryEditor";
import type { EditorHandle } from "./QueryEditor";
import { ResultTable } from "./ResultTable";
import * as api from "../api";
import type { DatabaseType, QueryResult } from "../types";

interface Tab {
  id: number;
  title: string;
  query: string;
  result: QueryResult | null;
  error: string | null;
  currentQuery: string;
}

interface Props {
  connectionId: string | null;
  dbType: DatabaseType | null;
  pendingQuery: string | null;
  onQueryConsumed: () => void;
  onExit?: () => void;
}

let tabCounter = 1;

export function QueryTabs(props: Props) {
  const [tabs, setTabs] = createSignal<Tab[]>([
    { id: tabCounter, title: "Query 1", query: "", result: null, error: null, currentQuery: "" },
  ]);
  const [activeTabId, setActiveTabId] = createSignal(1);
  const [editorHeight, setEditorHeight] = createSignal(220);
  const [dragging, setDragging] = createSignal(false);
  const [executing, setExecuting] = createSignal(false);

  let editorHandle: EditorHandle | null = null;

  function activeTab() {
    return tabs().find((t) => t.id === activeTabId()) || tabs()[0];
  }

  function addTab() {
    tabCounter++;
    const newTab: Tab = {
      id: tabCounter,
      title: `Query ${tabCounter}`,
      query: "",
      result: null,
      error: null,
      currentQuery: "",
    };
    setTabs((prev) => [...prev, newTab]);
    setActiveTabId(tabCounter);
  }

  function closeTab(id: number) {
    if (tabs().length <= 1) return;
    // Best-effort disconnect if the tab had an active connection
    if (props.connectionId) {
      api.disconnectDatabase(props.connectionId).catch(() => {});
    }
    const remaining = tabs().filter((t) => t.id !== id);
    setTabs(remaining);
    if (activeTabId() === id) {
      setActiveTabId(remaining[remaining.length - 1].id);
    }
  }

  function handleResult(result: QueryResult, query: string) {
    setTabs((prev) =>
      prev.map((t) =>
        t.id === activeTabId() ? { ...t, result, error: null, currentQuery: query } : t
      )
    );
  }

  function handleError(error: string) {
    setTabs((prev) =>
      prev.map((t) =>
        t.id === activeTabId() ? { ...t, error, result: null } : t
      )
    );
  }

  function handleEditorHandle(handle: EditorHandle) {
    editorHandle = handle;
  }

  function executeQuery() {
    editorHandle?.runQuery();
  }

  function cancelQuery() {
    if (props.connectionId) {
      api.cancelQuery(props.connectionId).catch(() => {});
    }
  }

  // Vertical resize between editor and results
  function startResize(e: MouseEvent) {
    // Don't start resize if clicking the execute button
    if ((e.target as HTMLElement).closest(".btn-execute")) return;
    e.preventDefault();
    setDragging(true);
    const startY = e.clientY;
    const startHeight = editorHeight();

    function onMove(ev: MouseEvent) {
      const delta = ev.clientY - startY;
      const newHeight = Math.max(80, Math.min(startHeight + delta, window.innerHeight - 200));
      setEditorHeight(newHeight);
    }

    function onUp() {
      setDragging(false);
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
    }

    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }

  return (
    <div class="query-tabs-container">
      <div class="tabs-bar">
        <For each={tabs()}>
          {(tab) => (
            <div
              class={`tab ${tab.id === activeTabId() ? "active" : ""}`}
              onClick={() => setActiveTabId(tab.id)}
            >
              <span class="tab-title">{tab.title}</span>
              <Show when={tabs().length > 1}>
                <button
                  class="tab-close"
                  onClick={(e) => { e.stopPropagation(); closeTab(tab.id); }}
                >&times;</button>
              </Show>
            </div>
          )}
        </For>
        <button class="btn-icon tab-add" onClick={addTab} title="New Tab">+</button>
        <Show when={props.onExit}>
          <button class="btn-exit" onClick={props.onExit} title="Exit to Home">
            <span class="exit-icon">⏻</span>
            <span>Exit</span>
          </button>
        </Show>
      </div>
      <div class="tab-content">
        <div class="editor-pane" style={{ height: `${editorHeight()}px` }}>
          <QueryEditor
            connectionId={props.connectionId}
            dbType={props.dbType}
            onResult={handleResult}
            onError={handleError}
            onExecutingChange={setExecuting}
            pendingQuery={props.pendingQuery}
            onQueryConsumed={props.onQueryConsumed}
            onHandle={handleEditorHandle}
          />
          <div class="editor-actions">
            <button
              class="btn-execute"
              onClick={executeQuery}
              disabled={!props.connectionId}
            >
              ▶ Execute Query
            </button>
            <Show when={executing()}>
              <button
                class="btn-cancel"
                onClick={cancelQuery}
              >
                ■ Cancel
              </button>
            </Show>
            <button
              class="btn-save-query"
              onClick={() => editorHandle?.runSave?.()}
              disabled={!props.connectionId}
            >
              Save
            </button>
          </div>
        </div>
        <div
          class={`resize-handle ${dragging() ? "active" : ""}`}
          onMouseDown={startResize}
        />
        <div class="results-pane">
          <ResultTable
            result={activeTab().result}
            error={activeTab().error}
            connectionId={props.connectionId}
            currentQuery={activeTab().currentQuery}
          />
        </div>
      </div>
    </div>
  );
}
