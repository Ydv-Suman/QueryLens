// Sidebar component — saved profiles, active connections, new connection dialog.

import { createSignal, createResource, For, Show } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, ConnectionInfo, DatabaseType } from "../types";
import { DB_TYPE_INFO } from "../types";
import { DbIcon } from "./DbIcon";
import { ConnectionDialog } from "./ConnectionDialog";
import { showAlert } from "./AlertDialog";

interface Props {
  onConnect: (connectionId: string) => void;
}

export function Sidebar(props: Props) {
  const [profiles, { refetch: refetchProfiles }] = createResource(() => api.getConnectionProfiles());
  const [connections, { refetch: refetchConnections }] = createResource(() => api.listConnections());
  const [showDialog, setShowDialog] = createSignal(false);

  async function connectProfile(profile: ConnectionProfile) {
    try {
      const connId = await api.connectDatabase({
        name: profile.name,
        db_type: profile.db_type,
        host: profile.host || undefined,
        port: profile.port || undefined,
        username: profile.username || undefined,
        database: profile.database || undefined,
        use_tls: profile.use_tls,
        read_only: profile.read_only,
        profile_id: profile.id,
      });
      props.onConnect(connId);
      refetchConnections();
    } catch (e: any) {
      showAlert(`Connection failed: ${e.message || e}`, "error");
    }
  }

  async function disconnect(id: string) {
    try {
      await api.disconnectDatabase(id);
      refetchConnections();
    } catch (e: any) {
      showAlert(`Disconnect failed: ${e.message || e}`, "error");
    }
  }

  async function deleteProfile(id: string) {
    if (!confirm("Delete this connection profile?")) return;
    try {
      await api.deleteConnectionProfile(id);
      refetchProfiles();
    } catch (e: any) {
      showAlert(`Delete failed: ${e.message || e}`, "error");
    }
  }

  function handleDialogConnect(connId: string) {
    setShowDialog(false);
    props.onConnect(connId);
    refetchProfiles();
    refetchConnections();
  }

  return (
    <div id="sidebar">
      <div class="sidebar-header">
        <h2>Connections</h2>
        <button class="btn-icon" onClick={() => setShowDialog(true)} title="New Connection">+</button>
      </div>
      <div class="connection-list">
        <For each={connections() || []}>
          {(conn) => {
            const info = DB_TYPE_INFO[conn.db_type] || { label: conn.db_type };
            return (
              <div class="active-connection connection-item" onClick={() => props.onConnect(conn.id)}>
                <span class="status-dot connected" />
                <DbIcon dbType={conn.db_type} />
                <div class="conn-info">
                  <span class="conn-name">{conn.name}</span>
                  <span class="conn-type">{info.label}</span>
                </div>
                <button
                  class="btn-icon disconnect-btn"
                  onClick={(e) => { e.stopPropagation(); disconnect(conn.id); }}
                  title="Disconnect"
                >&times;</button>
              </div>
            );
          }}
        </For>

        <Show when={(profiles() || []).length > 0}>
          <div class="section-label">Saved</div>
        </Show>

        <For each={profiles() || []}>
          {(profile) => {
            const isActive = () => (connections() || []).some(
              (c) => c.name === profile.name && c.db_type === profile.db_type
            );
            return (
              <Show when={!isActive()}>
                <div class="profile-item connection-item" onClick={() => connectProfile(profile)}>
                  <DbIcon dbType={profile.db_type} />
                  <div class="conn-info">
                    <span class="conn-name">{profile.name}</span>
                    <span class="conn-type">
                      {(DB_TYPE_INFO[profile.db_type] || { label: profile.db_type }).label} — {profile.host || "local"}:{profile.port || ""}
                    </span>
                  </div>
                  <button
                    class="btn-icon delete-profile-btn"
                    onClick={(e) => { e.stopPropagation(); deleteProfile(profile.id); }}
                    title="Delete"
                  >&times;</button>
                </div>
              </Show>
            );
          }}
        </For>

        <Show when={(profiles() || []).length === 0 && (connections() || []).length === 0}>
          <p class="empty-state">No connections yet</p>
        </Show>
      </div>

      <Show when={showDialog()}>
        <ConnectionDialog
          onClose={() => setShowDialog(false)}
          onConnect={handleDialogConnect}
        />
      </Show>
    </div>
  );
}
