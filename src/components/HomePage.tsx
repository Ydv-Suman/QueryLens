// Home page — landing screen showing all saved connections and an add button.
// User selects a connection to enter the workspace, or creates a new one.

import { createResource, For, Show } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, ConnectionInfo } from "../types";
import { DB_TYPE_INFO } from "../types";

interface Props {
  onSelectConnection: (connectionId: string) => void;
  onShowDialog: () => void;
  activeConnections: ConnectionInfo[];
}

export function HomePage(props: Props) {
  const [profiles] = createResource(() => api.getConnectionProfiles());

  async function connectAndSelect(profile: ConnectionProfile) {
    // Check if already connected
    const existing = props.activeConnections.find(
      (c) => c.name === profile.name && c.db_type === profile.db_type
    );
    if (existing) {
      props.onSelectConnection(existing.id);
      return;
    }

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
      props.onSelectConnection(connId);
    } catch (e: any) {
      alert(`Connection failed: ${e.message || e}`);
    }
  }

  function selectActive(conn: ConnectionInfo) {
    props.onSelectConnection(conn.id);
  }

  return (
    <div class="home-page">
      <div class="home-header">
        <h1 class="home-title">QueryLens</h1>
        <p class="home-subtitle">Universal Database Client</p>
      </div>

      <Show when={props.activeConnections.length > 0}>
        <div class="home-section">
          <h3 class="home-section-title">Active Connections</h3>
          <div class="home-grid">
            <For each={props.activeConnections}>
              {(conn) => {
                const info = DB_TYPE_INFO[conn.db_type] || { label: conn.db_type, category: "" };
                return (
                  <div class="home-card active" onClick={() => selectActive(conn)}>
                    <div class="card-status">
                      <span class="status-dot connected" />
                      <span class="card-category">{info.category}</span>
                    </div>
                    <div class="card-name">{conn.name}</div>
                    <div class="card-type">{info.label}</div>
                  </div>
                );
              }}
            </For>
          </div>
        </div>
      </Show>

      <div class="home-section">
        <h3 class="home-section-title">Saved Connections</h3>
        <div class="home-grid">
          <div class="home-card add-card" onClick={props.onShowDialog}>
            <div class="add-icon">+</div>
            <div class="card-name">New Connection</div>
          </div>
          <For each={profiles() || []}>
            {(profile) => {
              const info = DB_TYPE_INFO[profile.db_type] || { label: profile.db_type, category: "" };
              const isActive = () => props.activeConnections.some(
                (c) => c.name === profile.name && c.db_type === profile.db_type
              );
              return (
                <Show when={!isActive()}>
                  <div class="home-card" onClick={() => connectAndSelect(profile)}>
                    <div class="card-status">
                      <span class="card-category">{info.category}</span>
                    </div>
                    <div class="card-name">{profile.name}</div>
                    <div class="card-type">{info.label}</div>
                    <div class="card-host">{profile.host || "local"}:{profile.port || ""}</div>
                  </div>
                </Show>
              );
            }}
          </For>
        </div>
      </div>
    </div>
  );
}
