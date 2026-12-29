// Connection dialog — two-column form for creating, editing, and deleting database connections.
// Adapts visible fields based on the selected database type.

import { createSignal, createMemo, Show, For } from "solid-js";
import * as api from "../api";
import type { ConnectionProfile, DatabaseType } from "../types";
import { DB_TYPE_INFO } from "../types";
import { showAlert } from "./AlertDialog";

interface Props {
  onClose: () => void;
  onConnect: (connectionId: string) => void;
  onDeleted?: () => void;
  editProfile?: ConnectionProfile | null;
}

export function ConnectionDialog(props: Props) {
  const editing = props.editProfile;
  const initType = editing?.db_type || "postgresql";
  const initInfo = DB_TYPE_INFO[initType];

  const [name, setName] = createSignal(editing?.name || "");
  const [dbType, setDbType] = createSignal<DatabaseType>(initType);
  const [host, setHost] = createSignal(editing?.host || "localhost");
  const [port, setPort] = createSignal(editing?.port || initInfo?.defaultPort || 5432);
  const [username, setUsername] = createSignal(editing?.username || initInfo?.defaultUser || "");
  const [password, setPassword] = createSignal("");
  const [database, setDatabase] = createSignal(editing?.database || "");
  const [useTls, setUseTls] = createSignal(editing?.use_tls || false);
  const [readOnly, setReadOnly] = createSignal(editing?.read_only || false);
  const [testing, setTesting] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [deleting, setDeleting] = createSignal(false);

  const [connString, setConnString] = createSignal("");

  const info = createMemo(() => DB_TYPE_INFO[dbType()] || DB_TYPE_INFO.postgresql);
  const fields = createMemo(() => info().fields || {});

  // Parse a connection string URL and populate form fields
  function parseConnectionString(raw: string) {
    const s = raw.trim().replace(/^psql\s+/, "").replace(/^['"]|['"]$/g, "");
    let url: URL;
    try {
      // Handle schemes like postgresql://, postgres://, mongodb+srv://
      url = new URL(s.replace(/^postgres:/, "postgresql:"));
    } catch {
      return; // Not a valid URL, ignore
    }

    const schemeMap: Record<string, DatabaseType> = {
      postgresql: "postgresql", postgres: "postgresql",
      mysql: "mysql", mongodb: "mongodb", "mongodb+srv": "mongodb",
      redis: "redis", rediss: "redis",
      neo4j: "neo4j", "neo4j+s": "neo4j", bolt: "neo4j",
      cassandra: "cassandra", clickhouse: "clickhouse",
      elasticsearch: "elasticsearch", http: "elasticsearch", https: "elasticsearch",
      influxdb: "influxdb",
    };
    const scheme = s.split("://")[0].toLowerCase();
    const detectedType = schemeMap[scheme];
    if (detectedType) onDbTypeChange(detectedType);

    if (url.hostname) setHost(url.hostname);
    if (url.port) setPort(Number(url.port));
    if (url.username) setUsername(decodeURIComponent(url.username));
    if (url.password) setPassword(decodeURIComponent(url.password));
    const dbPath = url.pathname.replace(/^\//, "");
    if (dbPath) setDatabase(dbPath);

    const params = url.searchParams;
    if (params.get("sslmode") === "require" || params.get("ssl") === "true" || scheme === "rediss" || scheme === "neo4j+s") {
      setUseTls(true);
    }

    // Auto-fill name from host if empty
    if (!name()) setName(url.hostname.split(".")[0] || "");
  }

  // Field visibility helpers — default true unless explicitly false
  const showHost = createMemo(() => fields().host !== false);
  const showPort = createMemo(() => fields().port !== false);
  const showUsername = createMemo(() => fields().username !== false);
  const showPassword = createMemo(() => fields().password !== false);
  const showDatabase = createMemo(() => fields().database !== false);

  function onDbTypeChange(type: DatabaseType) {
    setDbType(type);
    const newInfo = DB_TYPE_INFO[type];
    if (newInfo?.defaultPort) setPort(newInfo.defaultPort);
    else setPort(0);
    if (newInfo?.defaultUser) setUsername(newInfo.defaultUser);
    if (newInfo?.fields?.host === false) setHost("");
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
      showAlert("Connection successful!", "success");
    } catch (e: any) {
      showAlert(`Connection failed: ${e.message || e}`, "error");
    } finally {
      setTesting(false);
    }
  }

  async function saveAndConnect() {
    if (!name()) { showAlert("Connection name is required.", "error"); return; }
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
      showAlert(e.message || String(e), "error");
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
      showAlert(`Delete failed: ${e.message || e}`, "error");
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div class="modal-overlay" onClick={(e) => { if (e.target === e.currentTarget) props.onClose(); }}>
      <div class="modal modal-wide">
        <h3>{editing ? "Edit Connection" : "New Connection"}</h3>

        {/* Connection string paste */}
        <Show when={!editing}>
          <div class="form-row">
            <label class="form-full">
              Paste Connection String
              <input
                type="text"
                value={connString()}
                onInput={(e) => setConnString(e.currentTarget.value)}
                onPaste={(e) => {
                  // Use pasted text directly for immediate parsing
                  const text = e.clipboardData?.getData("text") || "";
                  if (text) {
                    e.preventDefault();
                    setConnString(text);
                    parseConnectionString(text);
                  }
                }}
                onChange={(e) => parseConnectionString(e.currentTarget.value)}
                placeholder="postgresql://user:pass@host:5432/dbname?sslmode=require"
              />
            </label>
          </div>
        </Show>

        {/* Row 1: Name + Type */}
        <div class="form-row">
          <label>
            Connection Name
            <input type="text" value={name()} onInput={(e) => setName(e.currentTarget.value)} placeholder="My Database" required />
          </label>
          <label>
            Database Type
            <select value={dbType()} onChange={(e) => onDbTypeChange(e.currentTarget.value as DatabaseType)}>
              <For each={Object.entries(DB_TYPE_INFO)}>
                {([key, info]) => (
                  <option value={key}>{info.label} ({info.category})</option>
                )}
              </For>
            </select>
          </label>
        </div>

        {/* Row 2: Host + Port (conditional) */}
        <Show when={showHost() || showPort()}>
          <div class="form-row">
            <Show when={showHost()}>
              <label>
                Host
                <input type="text" value={host()} onInput={(e) => setHost(e.currentTarget.value)} placeholder="localhost" />
              </label>
            </Show>
            <Show when={showPort()}>
              <label>
                Port
                <input type="number" value={port()} onInput={(e) => setPort(Number(e.currentTarget.value))} />
              </label>
            </Show>
          </div>
        </Show>

        {/* Row 3: Username + Password (conditional) */}
        <Show when={showUsername() || showPassword()}>
          <div class="form-row">
            <Show when={showUsername()}>
              <label>
                Username
                <input type="text" value={username()} onInput={(e) => setUsername(e.currentTarget.value)} placeholder={fields().usernamePlaceholder || ""} />
              </label>
            </Show>
            <Show when={showPassword()}>
              <label>
                {fields().passwordLabel || "Password"}
                <input type="password" value={password()} onInput={(e) => setPassword(e.currentTarget.value)} placeholder={editing ? "(unchanged if empty)" : (fields().passwordPlaceholder || "")} />
              </label>
            </Show>
          </div>
        </Show>

        {/* Row 4: Database / File Path / Keyspace / Org (conditional) */}
        <Show when={showDatabase()}>
          <div class="form-row">
            <label class="form-full">
              {fields().databaseLabel || "Database"}
              <input type="text" value={database()} onInput={(e) => setDatabase(e.currentTarget.value)} placeholder={fields().databasePlaceholder || "mydb"} />
            </label>
          </div>
        </Show>

        {/* Row 5: Options */}
        <div class="form-row">
          <div class="checkbox-group">
            <Show when={showHost()}>
              <label>
                <input type="checkbox" checked={useTls()} onChange={(e) => setUseTls(e.currentTarget.checked)} />
                Use TLS
              </label>
            </Show>
            <label>
              <input type="checkbox" checked={readOnly()} onChange={(e) => setReadOnly(e.currentTarget.checked)} />
              Read Only
            </label>
          </div>
        </div>

        {/* Actions */}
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
            {saving() ? "Saving..." : "Save & Connect"}
          </button>
        </div>

      </div>
    </div>
  );
}
