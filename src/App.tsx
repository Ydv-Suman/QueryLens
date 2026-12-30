// Root application component — home page or workspace based on connection state.

import { createSignal, createResource, Show, onMount } from "solid-js";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { HomePage } from "./components/HomePage";
import { ConnectionDialog } from "./components/ConnectionDialog";
import { QueryTabs } from "./components/QueryTabs";
import { StructureTree } from "./components/StructureTree";
import { HistoryPanel } from "./components/HistoryPanel";
import { SavedQueries } from "./components/SavedQueries";
import * as api from "./api";
import type { ConnectionProfile } from "./types";
import { refreshProfiles } from "./components/HomePage";
import { AlertDialog } from "./components/AlertDialog";

export default function App() {
  const [activeConnectionId, setActiveConnectionId] = createSignal<string | null>(null);
  const [activeTab, setActiveTab] = createSignal<"tree" | "history" | "saved">("tree");
  const [pendingQuery, setPendingQuery] = createSignal<string | null>(null);
  const [showDialog, setShowDialog] = createSignal(false);
  const [connectionError, setConnectionError] = createSignal("");
  const [editingProfile, setEditingProfile] = createSignal<ConnectionProfile | null>(null);
  const [sidebarWidth, setSidebarWidth] = createSignal(260);
  const [sidebarDragging, setSidebarDragging] = createSignal(false);
  const [connections, { refetch: refetchConnections }] = createResource(() => api.listConnections(), { initialValue: [] });
  const [updateAvailable, setUpdateAvailable] = createSignal<{ version: string; body?: string } | null>(null);
  const [updating, setUpdating] = createSignal(false);

  // Check for updates in background — does not block startup
  onMount(() => {
    check({ timeout: 10000 }).then(async (update) => {
      if (update) {
        setUpdateAvailable({ version: update.version, body: update.body });
      }
    }).catch(() => {
      // Silently ignore — no network, no endpoint, etc.
    });
  });

  async function installUpdate() {
    setUpdating(true);
    try {
      const update = await check();
      if (update) {
        await update.downloadAndInstall();
        await relaunch();
      }
    } catch (e) {
      setUpdating(false);
      console.error("Update failed:", e);
    }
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
    setEditingProfile(null);
    refreshProfiles();
    enterWorkspace(connId);
  }

  function openEditDialog(profile: ConnectionProfile, error = "") {
    setConnectionError(error);
    setEditingProfile(profile);
    setShowDialog(true);
  }

  function handleDialogClose() {
    setShowDialog(false);
    setEditingProfile(null);
  }

  function handleProfileDeleted() {
    setShowDialog(false);
    setEditingProfile(null);
    refreshProfiles();
  }

  function startSidebarResize(e: MouseEvent) {
    e.preventDefault();
    setSidebarDragging(true);
    const startX = e.clientX;
    const startWidth = sidebarWidth();
    function onMove(ev: MouseEvent) {
      const delta = ev.clientX - startX;
      setSidebarWidth(Math.max(160, Math.min(startWidth + delta, window.innerWidth - 400)));
    }
    function onUp() {
      setSidebarDragging(false);
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
    }
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }

  function goHome() {
    setActiveConnectionId(null);
    refetchConnections();
  }

  return (
    <>
      <Show when={updateAvailable()}>
        <div class="update-banner">
          <span>QueryLens {updateAvailable()!.version} is available.</span>
          <button class="update-btn" onClick={installUpdate} disabled={updating()}>
            {updating() ? "Updating..." : "Update Now"}
          </button>
          <button class="update-dismiss" onClick={() => setUpdateAvailable(null)}>&times;</button>
        </div>
      </Show>
      <Show when={!activeConnectionId()}>
        <HomePage
          onSelectConnection={enterWorkspace}
          onShowDialog={() => setShowDialog(true)}
          onEditProfile={openEditDialog}
          activeConnections={connections() || []}
        />
      </Show>

      <Show when={activeConnectionId()}>
        <div class="workspace">
          <aside id="sidebar-panel" style={{ width: `${sidebarWidth()}px` }}>
            <div class="sidebar-header">
              <h2>Explorer</h2>
            </div>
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
          <div
            class={`resize-handle-horizontal ${sidebarDragging() ? "active" : ""}`}
            onMouseDown={startSidebarResize}
          />
          <main id="main-panel">
            <QueryTabs
              connectionId={activeConnectionId()}
              dbType={(connections() || []).find((c) => c.id === activeConnectionId())?.db_type ?? null}
              pendingQuery={pendingQuery()}
              onQueryConsumed={() => setPendingQuery(null)}
              onExit={goHome}
            />
          </main>
        </div>
      </Show>

      <Show when={showDialog()}>
        <ConnectionDialog
          onClose={handleDialogClose}
          onConnect={handleDialogConnect}
          onDeleted={handleProfileDeleted}
          editProfile={editingProfile()}
          initialError={editingProfile() ? connectionError() : ""}
        />
      </Show>

      <AlertDialog />
    </>
  );
}
