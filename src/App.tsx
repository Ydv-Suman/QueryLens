// Root application component — three-panel layout: sidebar, editor, results.

import { createSignal } from "solid-js";
import { Sidebar } from "./components/Sidebar";
import { QueryEditor } from "./components/QueryEditor";
import { ResultTable } from "./components/ResultTable";
import { StructureTree } from "./components/StructureTree";
import type { QueryResult } from "./types";

export default function App() {
  const [activeConnectionId, setActiveConnectionId] = createSignal<string | null>(null);
  const [queryResult, setQueryResult] = createSignal<QueryResult | null>(null);
  const [queryError, setQueryError] = createSignal<string | null>(null);

  function handleResult(result: QueryResult) {
    setQueryResult(result);
    setQueryError(null);
  }

  function handleError(error: string) {
    setQueryError(error);
    setQueryResult(null);
  }

  return (
    <>
      <aside id="sidebar-panel">
        <Sidebar onConnect={setActiveConnectionId} />
        <StructureTree connectionId={activeConnectionId()} />
      </aside>
      <main id="main-panel">
        <QueryEditor
          connectionId={activeConnectionId()}
          onResult={handleResult}
          onError={handleError}
        />
        <ResultTable result={queryResult()} error={queryError()} />
      </main>
    </>
  );
}
