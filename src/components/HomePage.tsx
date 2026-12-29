// Home page — left sidebar with app name + saved connections, center area with new connection button.

import { createSignal, createResource, For, Show } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, ConnectionInfo } from "../types";
import { DB_TYPE_INFO } from "../types";

// Global refresh trigger for profiles list
const [profilesVersion, setProfilesVersion] = createSignal(0);
export function refreshProfiles() { setProfilesVersion((v) => v + 1); }

/** Simple text-based icons per DB category. */
const DB_ICONS: Record<string, string> = {
  postgresql: "🐘",
  mysql: "🐬",
  sqlite: "📦",
  sqlserver: "🗄️",
  cockroachdb: "🪳",
  clickhouse: "⚡",
  mongodb: "🍃",
  redis: "🔴",
  elasticsearch: "🔍",
  cassandra: "👁️",
  neo4j: "🔗",
  qdrant: "📐",
  influxdb: "📈",
  kafka: "📨",
};

interface Props {
  onSelectConnection: (connectionId: string) => void;
  onShowDialog: () => void;
  onEditProfile?: (profile: ConnectionProfile) => void;
  activeConnections: ConnectionInfo[];
}

export function HomePage(props: Props) {
  const [profiles] = createResource(
    () => profilesVersion(),
    () => api.getConnectionProfiles()
  );

  async function connectAndSelect(profile: ConnectionProfile) {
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

  function allConnections() {
    const saved = profiles() || [];
    const activeNames = new Set(
      props.activeConnections.map((c) => `${c.name}::${c.db_type}`)
    );
    return {
      active: props.activeConnections,
      saved: saved.filter(
        (p) => !activeNames.has(`${p.name}::${p.db_type}`)
      ),
    };
  }

  function dbIcon(dbType: string): string {
    return DB_ICONS[dbType] || "🗃️";
  }

  return (
    <div class="home-layout">
      <aside class="home-sidebar">
        <div class="home-sidebar-header">
          <h1 class="home-app-name">QueryLens</h1>
        </div>
        <div class="home-conn-label">Saved Connections</div>
        <div class="home-conn-list">
          <Show when={allConnections().active.length > 0}>
            <For each={allConnections().active}>
              {(conn) => {
                const info = DB_TYPE_INFO[conn.db_type] || { label: conn.db_type, category: "" };
                return (
                  <div class="home-conn-item active" onClick={() => selectActive(conn)}>
                    <span class="home-conn-icon">{dbIcon(conn.db_type)}</span>
                    <span class="home-conn-name">{conn.name}</span>
                    <span class="home-conn-dot connected" title="Connected" />
                  </div>
                );
              }}
            </For>
          </Show>
          <For each={allConnections().saved}>
            {(profile) => (
              <div class="home-conn-item" onClick={() => connectAndSelect(profile)}>
                <span class="home-conn-icon">{dbIcon(profile.db_type)}</span>
                <span class="home-conn-name">{profile.name}</span>
                <button
                  class="home-conn-edit"
                  onClick={(e) => { e.stopPropagation(); props.onEditProfile?.(profile); }}
                  title="Edit"
                >✎</button>
              </div>
            )}
          </For>
          <Show when={!profiles.loading && (profiles() || []).length === 0 && props.activeConnections.length === 0}>
            <div class="home-conn-empty">No saved connections</div>
          </Show>
        </div>
      </aside>
      <main class="home-main">
        <button class="home-new-btn" onClick={props.onShowDialog}>
          <span class="home-new-icon">+</span>
          <span>New Connection</span>
        </button>
      </main>
    </div>
  );
}
