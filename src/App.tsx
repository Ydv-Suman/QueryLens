// Root application component — home page or workspace based on connection state.

import { createSignal, createResource, Show } from "solid-js";
import { HomePage } from "./components/HomePage";
import { ConnectionDialog } from "./components/ConnectionDialog";
import { Sidebar } from "./components/Sidebar";
import { QueryEditor } from "./components/QueryEditor";
import { ResultTable } from "./components/ResultTable";
import { StructureTree } from "./components/StructureTree";
import { HistoryPanel } from "./components/HistoryPanel";
import { SavedQueries } from "./components/SavedQueries";
import { StatusBar } from "./components/StatusBar";
import * as api from "./api";
import type { QueryResult } from "./types";

export default function App() {
  const [activeConnectionId, setActiveConnectionId] = createSignal<string | null>(null);
  const [queryResult, setQueryResult] = createSignal<QueryResult | null>(null);
  const [queryError, setQueryError] = createSignal<string | null>(null);
  const [activeTab, setActiveTab] = createSignal<"tree" | "history" | "saved">("tree");
  const [pendingQuery, setPendingQuery] = createSignal<string | null>(null);
  const [currentQuery, setCurrentQuery] = createSignal("");
  const [showDialog, setShowDialog] = createSignal(false);
  const [connections, { refetch: refetchConnections }] = createResource(() => api.listConnections(), { initialValue: [] });

  function handleResult(result: QueryResult, query: string) {
    setQueryResult(result);
    setQueryError(null);
    setCurrentQuery(query);
  }

  function handleError(error: string) {
    setQueryError(error);
    setQueryResult(null);
  }

  function selectQuery(query: string) {
    setPendingQuery(query);
  }

  function enterWorkspace(connectionId: string) {
    setActiveConnectionId(connectionId);
    refetchConnections();
  }

  function handleDialogConnect(connId: string) {
    setShowDialog(false);
    enterWorkspace(connId);
  }

  function goHome() {
    setActiveConnectionId(null);
    setQueryResult(null);
    setQueryError(null);
    refetchConnections();
  }

  return (
    <>
      <Show when={!activeConnectionId()}>
        <HomePage
          onSelectConnection={enterWorkspace}
          onShowDialog={() => setShowDialog(true)}
          activeConnections={connections() || []}
        />
      </Show>

      <Show when={activeConnectionId()}>
        <aside id="sidebar-panel">
          <div class="sidebar-header">
            <button class="btn-icon" onClick={goHome} title="Home">&larr;</button>
            <h2>Workspace</h2>
          </div>
          <Sidebar onConnect={enterWorkspace} />
          <div class="sidebar-tabs">
            <button class={`sidebar-tab ${activeTab() === "tree" ? "active" : ""}`} onClick={() => setActiveTab("tree")}>Structure</button>
            <button class={`sidebar-tab ${activeTab() === "saved" ? "active" : ""}`} onClick={() => setActiveTab("saved")}>Saved</button>
            <button class={`sidebar-tab ${activeTab() === "history" ? "active" : ""}`} onClick={() => setActiveTab("history")}>History</button>
          </div>
          <div class="sidebar-tab-content">
            {activeTab() === "tree" && <StructureTree connectionId={activeConnectionId()} onGenerateQuery={selectQuery} />}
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
          <ResultTable result={queryResult()} error={queryError()} connectionId={activeConnectionId()} currentQuery={currentQuery()} />
          <StatusBar connectionId={activeConnectionId()} connections={connections() || []} />
        </main>
      </Show>

      <Show when={showDialog()}>
        <ConnectionDialog onClose={() => setShowDialog(false)} onConnect={handleDialogConnect} />
      </Show>
    </>
  );
}
