// Root application component — three-panel layout: sidebar, editor, results.

import { createSignal } from "solid-js";
import { Sidebar } from "./components/Sidebar";
import { QueryEditor } from "./components/QueryEditor";
import { ResultTable } from "./components/ResultTable";
import { StructureTree } from "./components/StructureTree";
import { HistoryPanel } from "./components/HistoryPanel";
import type { QueryResult } from "./types";

export default function App() {
  const [activeConnectionId, setActiveConnectionId] = createSignal<string | null>(null);
  const [queryResult, setQueryResult] = createSignal<QueryResult | null>(null);
  const [queryError, setQueryError] = createSignal<string | null>(null);
  const [showHistory, setShowHistory] = createSignal(false);
  const [pendingQuery, setPendingQuery] = createSignal<string | null>(null);

  function handleResult(result: QueryResult) {
    setQueryResult(result);
    setQueryError(null);
  }

  function handleError(error: string) {
    setQueryError(error);
    setQueryResult(null);
  }

  function selectHistoryQuery(query: string) {
    setPendingQuery(query);
  }

  return (
    <>
      <aside id="sidebar-panel">
        <Sidebar onConnect={setActiveConnectionId} />
        <div class="sidebar-actions">
          <button
            class={`btn-secondary sidebar-btn ${showHistory() ? "active" : ""}`}
            onClick={() => setShowHistory(!showHistory())}
          >
            History
          </button>
        </div>
        <StructureTree connectionId={activeConnectionId()} />
        <HistoryPanel visible={showHistory()} onSelectQuery={selectHistoryQuery} />
      </aside>
      <main id="main-panel">
        <QueryEditor
          connectionId={activeConnectionId()}
          onResult={handleResult}
          onError={handleError}
          pendingQuery={pendingQuery()}
          onQueryConsumed={() => setPendingQuery(null)}
        />
        <ResultTable result={queryResult()} error={queryError()} />
      </main>
    </>
  );
}
