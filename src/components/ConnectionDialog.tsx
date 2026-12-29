// Connection dialog — two-column form for creating, editing, and deleting database connections.

import { createSignal } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, DatabaseType } from "../types";
import { DB_TYPE_INFO } from "../types";

interface Props {
  onClose: () => void;
  onConnect: (connectionId: string) => void;
  onDeleted?: () => void;
  editProfile?: ConnectionProfile | null;
}

export function ConnectionDialog(props: Props) {
  const editing = props.editProfile;
  const [name, setName] = createSignal(editing?.name || "");
  const [dbType, setDbType] = createSignal<DatabaseType>(editing?.db_type || "postgresql");
  const [host, setHost] = createSignal(editing?.host || "localhost");
  const [port, setPort] = createSignal(editing?.port || DB_TYPE_INFO[editing?.db_type || "postgresql"]?.defaultPort || 5432);
  const [username, setUsername] = createSignal(editing?.username || "postgres");
  const [password, setPassword] = createSignal("");
  const [database, setDatabase] = createSignal(editing?.database || "");
  const [useTls, setUseTls] = createSignal(editing?.use_tls || false);
  const [readOnly, setReadOnly] = createSignal(editing?.read_only || false);
  const [testing, setTesting] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [deleting, setDeleting] = createSignal(false);

  function onDbTypeChange(type: DatabaseType) {
    setDbType(type);
    const info = DB_TYPE_INFO[type];
    if (info?.defaultPort) setPort(info.defaultPort);
    if (type === "sqlite") {
      setHost("");
      setPort(0);
    }
  }

  async function testConn() {
    setTesting(true);
    try {
      const connId = await api.connectDatabase({
        name: "test",
        db_type: dbType(),
        host: host() || undefined,
        port: port() || undefined,
        username: username() || undefined,
        password: password() || undefined,
        database: database() || undefined,
        use_tls: useTls(),
        read_only: false,
      });
      await api.disconnectDatabase(connId);
      alert("Connection successful!");
    } catch (e: any) {
      alert(`Connection failed: ${e.message || e}`);
    } finally {
      setTesting(false);
    }
  }

  async function saveAndConnect() {
    if (!name()) { alert("Name required"); return; }
    setSaving(true);
    try {
      const profileId = await api.saveConnectionProfile({
        name: name(),
        db_type: dbType(),
        host: host() || undefined,
        port: port() || undefined,
        username: username() || undefined,
        password: password() || undefined,
        database: database() || undefined,
        use_tls: useTls(),
        read_only: readOnly(),
        id: editing?.id,
      });

      const connId = await api.connectDatabase({
        name: name(),
        db_type: dbType(),
        host: host() || undefined,
        port: port() || undefined,
        username: username() || undefined,
        password: password() || undefined,
        database: database() || undefined,
        use_tls: useTls(),
        read_only: readOnly(),
        profile_id: profileId,
      });

      props.onConnect(connId);
    } catch (e: any) {
      alert(`Error: ${e.message || e}`);
    } finally {
      setSaving(false);
    }
  }

  async function deleteProfile() {
    if (!editing?.id) return;
    if (!confirm(`Delete connection "${editing.name}"? This cannot be undone.`)) return;
    setDeleting(true);
    try {
      await api.deleteConnectionProfile(editing.id);
      props.onDeleted?.();
      props.onClose();
    } catch (e: any) {
      alert(`Delete failed: ${e.message || e}`);
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div class="modal-overlay" onClick={(e) => { if (e.target === e.currentTarget) props.onClose(); }}>
      <div class="modal modal-wide">
        <h3>{editing ? "Edit Connection" : "New Connection"}</h3>
        <div class="form-row">
          <label>
            Connection Name
            <input type="text" value={name()} onInput={(e) => setName(e.currentTarget.value)} placeholder="My Database" required />
          </label>
          <label>
            Database Type
            <select value={dbType()} onChange={(e) => onDbTypeChange(e.currentTarget.value as DatabaseType)}>
              <option value="postgresql">PostgreSQL</option>
              <option value="mysql">MySQL</option>
              <option value="sqlite">SQLite</option>
            </select>
          </label>
        </div>
        <div class="form-row">
          <label>
            Host
            <input type="text" value={host()} onInput={(e) => setHost(e.currentTarget.value)} placeholder={dbType() === "sqlite" ? "N/A" : "localhost"} disabled={dbType() === "sqlite"} />
          </label>
          <label>
            Port
            <input type="number" value={port()} onInput={(e) => setPort(Number(e.currentTarget.value))} disabled={dbType() === "sqlite"} />
          </label>
        </div>
        <div class="form-row">
          <label>
            Username
            <input type="text" value={username()} onInput={(e) => setUsername(e.currentTarget.value)} />
          </label>
          <label>
            Password
            <input type="password" value={password()} onInput={(e) => setPassword(e.currentTarget.value)} placeholder={editing ? "(unchanged if empty)" : ""} />
          </label>
        </div>
        <div class="form-row">
          <label class="form-full">
            Database {dbType() === "sqlite" ? "(file path)" : ""}
            <input type="text" value={database()} onInput={(e) => setDatabase(e.currentTarget.value)} placeholder={dbType() === "sqlite" ? "/path/to/db.sqlite" : "mydb"} />
          </label>
        </div>
        <div class="form-row">
          <div class="checkbox-group">
            <label>
              <input type="checkbox" checked={useTls()} onChange={(e) => setUseTls(e.currentTarget.checked)} />
              Use TLS
            </label>
            <label>
              <input type="checkbox" checked={readOnly()} onChange={(e) => setReadOnly(e.currentTarget.checked)} />
              Read Only
            </label>
          </div>
        </div>
        <div class="modal-actions">
          {editing && (
            <button class="btn-danger" onClick={deleteProfile} disabled={deleting()}>
              {deleting() ? "Deleting..." : "Delete"}
            </button>
          )}
          <span class="modal-actions-spacer" />
          <button class="btn-secondary" onClick={props.onClose}>Cancel</button>
          <button class="btn-secondary" onClick={testConn} disabled={testing()}>
            {testing() ? "Testing..." : "Test Connection"}
          </button>
          <button class="btn-primary" onClick={saveAndConnect} disabled={saving()}>
            {saving() ? "Saving..." : editing ? "Save & Connect" : "Save & Connect"}
          </button>
        </div>
      </div>
    </div>
  );
}
