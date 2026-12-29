// Root application component — three-panel layout: sidebar, editor, results.

import { createSignal } from "solid-js";
import { Sidebar } from "./components/Sidebar";
import { QueryEditor } from "./components/QueryEditor";
import { ResultTable } from "./components/ResultTable";
import { StructureTree } from "./components/StructureTree";
import { HistoryPanel } from "./components/HistoryPanel";
import { SavedQueries } from "./components/SavedQueries";
import type { QueryResult } from "./types";

export default function App() {
  const [activeConnectionId, setActiveConnectionId] = createSignal<string | null>(null);
  const [queryResult, setQueryResult] = createSignal<QueryResult | null>(null);
  const [queryError, setQueryError] = createSignal<string | null>(null);
  const [activeTab, setActiveTab] = createSignal<"tree" | "history" | "saved">("tree");
  const [pendingQuery, setPendingQuery] = createSignal<string | null>(null);

  function handleResult(result: QueryResult) {
    setQueryResult(result);
    setQueryError(null);
  }

  function handleError(error: string) {
    setQueryError(error);
    setQueryResult(null);
  }

  function selectQuery(query: string) {
    setPendingQuery(query);
  }

  return (
    <>
      <aside id="sidebar-panel">
        <Sidebar onConnect={setActiveConnectionId} />
        <div class="sidebar-tabs">
          <button
            class={`sidebar-tab ${activeTab() === "tree" ? "active" : ""}`}
            onClick={() => setActiveTab("tree")}
          >Structure</button>
          <button
            class={`sidebar-tab ${activeTab() === "saved" ? "active" : ""}`}
            onClick={() => setActiveTab("saved")}
          >Saved</button>
          <button
            class={`sidebar-tab ${activeTab() === "history" ? "active" : ""}`}
            onClick={() => setActiveTab("history")}
          >History</button>
        </div>
        <div class="sidebar-tab-content">
          {activeTab() === "tree" && <StructureTree connectionId={activeConnectionId()} />}
          {activeTab() === "history" && <HistoryPanel visible={true} onSelectQuery={selectQuery} />}
          {activeTab() === "saved" && <SavedQueries visible={true} connectionId={activeConnectionId()} onSelectQuery={selectQuery} />}
        </div>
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
