// Home page — left sidebar with app name + saved connections, center area with new connection button.

import { createSignal, createResource, For, Show } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, ConnectionInfo } from "../types";
import { DB_TYPE_INFO } from "../types";
import { DbIcon } from "./DbIcon";

// Global refresh trigger for profiles list
const [profilesVersion, setProfilesVersion] = createSignal(0);
export function refreshProfiles() { setProfilesVersion((v) => v + 1); }

interface Props {
  onSelectConnection: (connectionId: string) => void;
  onShowDialog: () => void;
  onEditProfile: (profile: ConnectionProfile, error?: string) => void;
  activeConnections: ConnectionInfo[];
}

export function HomePage(props: Props) {
  const [profiles] = createResource(
    () => profilesVersion(),
    () => api.getConnectionProfiles()
  );

  const [connecting, setConnecting] = createSignal(false);
  async function connectAndSelect(profile: ConnectionProfile) {
    if (connecting()) return;
    const existing = props.activeConnections.find(
      (c) => c.name === profile.name && c.db_type === profile.db_type
    );
    if (existing) {
      props.onSelectConnection(existing.id);
      return;
    }

    setConnecting(true);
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
      props.onEditProfile(profile, e.message || String(e));
    } finally {
      setConnecting(false);
    }
  }

  function selectActive(conn: ConnectionInfo) {
    props.onSelectConnection(conn.id);
  }

  function profileForConn(conn: ConnectionInfo): ConnectionProfile | undefined {
    return (profiles() || []).find((p) => p.name === conn.name && p.db_type === conn.db_type);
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
                const profile = profileForConn(conn);
                return (
                  <div class="home-conn-item active" onClick={() => selectActive(conn)}>
                    <span class="home-conn-icon"><DbIcon dbType={conn.db_type} size={20} /></span>
                    <span class="home-conn-name">{conn.name}</span>
                    <span class="home-conn-dot connected" title="Connected" />
                    <span class="home-conn-spacer" />
                    {profile && (
                      <button
                        class="home-conn-edit"
                        onClick={(e) => { e.stopPropagation(); if (!connecting()) props.onEditProfile(profile); }}
                        title="Edit"
                      >✎</button>
                    )}
                  </div>
                );
              }}
            </For>
          </Show>
          <For each={allConnections().saved}>
            {(profile) => (
              <div class="home-conn-item" onClick={() => connectAndSelect(profile)}>
                <span class="home-conn-icon"><DbIcon dbType={profile.db_type} size={20} /></span>
                <span class="home-conn-name">{profile.name}</span>
                <span class="home-conn-spacer" />
                <button
                  class="home-conn-edit"
                  onClick={(e) => { e.stopPropagation(); if (!connecting()) props.onEditProfile(profile); }}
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
        <button class="home-new-btn" disabled={connecting()} onClick={props.onShowDialog}>
          <span class="home-new-icon">+</span>
          <span>New Connection</span>
        </button>
      </main>
    </div>
  );
}
