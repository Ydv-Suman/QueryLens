// Saved queries panel — bookmark and reuse frequent queries.

import { createSignal, createResource, For, Show } from "solid-js";
import * as api from "../api";
import { showAlert } from "./AlertDialog";

// Global refresh trigger — bump after save/delete to refetch list
const [savedQueriesVersion, setSavedQueriesVersion] = createSignal(0);
export function refreshSavedQueries() { setSavedQueriesVersion((v) => v + 1); }

interface Props {
  visible: boolean;
  connectionId: string | null;
  onSelectQuery: (query: string) => void;
}

export function SavedQueries(props: Props) {
  const [queries, { refetch }] = createResource(
    () => ({ visible: props.visible, connId: props.connectionId, v: savedQueriesVersion() }),
    async ({ visible, connId }) => {
      if (!visible) return [];
      return api.getSavedQueries(connId || undefined);
    }
  );

  async function deleteQuery(id: string) {
    await api.deleteSavedQuery(id);
    refreshSavedQueries();
  }

  return (
    <Show when={props.visible}>
      <div class="saved-queries-panel">
        <div class="history-header">
          <span class="section-label">Saved Queries</span>
        </div>
        <div class="history-list">
          <For each={queries() || []} fallback={<p class="empty-state">No saved queries</p>}>
            {(sq) => (
              <div class="history-item" onClick={() => props.onSelectQuery(sq.query)} title={sq.query}>
                <div class="saved-query-name">{sq.name}</div>
                <div class="history-query">{sq.query.substring(0, 60)}{sq.query.length > 60 ? "..." : ""}</div>
                <button class="btn-icon delete-sq-btn" onClick={(e) => { e.stopPropagation(); deleteQuery(sq.id); }}>&times;</button>
              </div>
            )}
          </For>
        </div>
      </div>
    </Show>
  );
}

// Inline save dialog
export function SaveQueryDialog(props: { query: string; connectionId: string | null; onClose: () => void; onSaved: () => void }) {
  const [name, setName] = createSignal("");

  const [saving, setSaving] = createSignal(false);

  async function save() {
    if (!name()) return;
    setSaving(true);
    try {
      await api.saveQuery(name(), props.query, undefined);
      refreshSavedQueries();
      props.onSaved();
      props.onClose();
    } catch (e: any) {
      showAlert(`Save failed: ${e.message || e}`, "error");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div class="modal-overlay" onClick={(e) => { if (e.target === e.currentTarget) props.onClose(); }}>
      <div class="modal" style="width: 320px">
        <h3>Save Query</h3>
        <label>
          Name
          <input type="text" value={name()} onInput={(e) => setName(e.currentTarget.value)} placeholder="Query name" autofocus />
        </label>
        <div class="saved-query-preview">{props.query.substring(0, 200)}</div>
        <div class="modal-actions">
          <button class="btn-secondary" onClick={props.onClose}>Cancel</button>
          <button class="btn-primary" onClick={save} disabled={saving() || !name()}>
            {saving() ? "Saving..." : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}
