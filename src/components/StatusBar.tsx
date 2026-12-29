// Status bar — shows active connection info, database type, and server version.

import { createResource, Show } from "solid-js";
import * as api from "../api";
import { DB_TYPE_INFO } from "../types";
import type { ConnectionInfo } from "../types";

interface Props {
  connectionId: string | null;
  connections: ConnectionInfo[];
}

export function StatusBar(props: Props) {
  const activeConn = () => props.connections.find((c) => c.id === props.connectionId);

  const [version] = createResource(
    () => props.connectionId,
    async (connId) => {
      if (!connId) return "";
      try {
        return await api.getServerVersion(connId);
      } catch {
        return "";
      }
    }
  );

  return (
    <div class="status-bar">
      <Show when={activeConn()} fallback={<span class="status-item">No connection</span>}>
        {(conn) => {
          const info = () => DB_TYPE_INFO[conn().db_type] || { label: conn().db_type, category: "" };
          return (
            <>
              <span class="status-dot connected" />
              <span class="status-item">{conn().name}</span>
              <span class="status-separator">|</span>
              <span class="status-item">{info().label}</span>
              <Show when={conn().read_only}>
                <span class="status-badge read-only">READ ONLY</span>
              </Show>
              <Show when={version()}>
                <span class="status-separator">|</span>
                <span class="status-item version">{version()}</span>
              </Show>
            </>
          );
        }}
      </Show>
    </div>
  );
}
