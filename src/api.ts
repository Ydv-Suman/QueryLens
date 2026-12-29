// Tauri IPC wrapper — all backend calls go through here.
// Provides typed functions matching Rust commands.

import { invoke } from "@tauri-apps/api/core";
import type {
  ConnectionInfo,
  ConnectionProfile,
  DatabaseType,
  QueryHistoryEntry,
  QueryResult,
  SavedQuery,
  StructureNode,
} from "./types";

// --- Connections ---

export async function connectDatabase(params: {
  name: string;
  db_type: DatabaseType;
  host?: string;
  port?: number;
  username?: string;
  password?: string;
  database?: string;
  use_tls: boolean;
  read_only: boolean;
  profile_id?: string;
}): Promise<string> {
  return invoke("connect_database", {
    name: params.name,
    dbType: params.db_type,
    host: params.host,
    port: params.port,
    username: params.username,
    password: params.password,
    database: params.database,
    useTls: params.use_tls,
    readOnly: params.read_only,
    profileId: params.profile_id,
  });
}

export async function disconnectDatabase(connectionId: string): Promise<void> {
  return invoke("disconnect_database", { connectionId });
}

export async function testConnection(connectionId: string): Promise<string> {
  return invoke("test_connection", { connectionId });
}

export async function listConnections(): Promise<ConnectionInfo[]> {
  return invoke("list_connections");
}

export async function getServerVersion(connectionId: string): Promise<string> {
  return invoke("get_server_version", { connectionId });
}

// --- Queries ---

export async function executeQuery(
  connectionId: string,
  query: string,
  batchSize?: number,
  offset?: number
): Promise<QueryResult> {
  return invoke("execute_query", {
    connectionId,
    query,
    batchSize,
    offset,
  });
}

export async function cancelQuery(connectionId: string): Promise<void> {
  return invoke("cancel_query", { connectionId });
}

export async function listStructures(
  connectionId: string,
  parent?: string
): Promise<StructureNode[]> {
  return invoke("list_structures", { connectionId, parent });
}

// --- Profiles ---

export async function saveConnectionProfile(params: {
  name: string;
  db_type: DatabaseType;
  host?: string;
  port?: number;
  username?: string;
  password?: string;
  database?: string;
  use_tls: boolean;
  read_only: boolean;
  id?: string;
}): Promise<string> {
  return invoke("save_connection_profile", {
    name: params.name,
    dbType: params.db_type,
    host: params.host,
    port: params.port,
    username: params.username,
    password: params.password,
    database: params.database,
    useTls: params.use_tls,
    readOnly: params.read_only,
    id: params.id,
  });
}

export async function getConnectionProfiles(): Promise<ConnectionProfile[]> {
  return invoke("get_connection_profiles");
}

export async function deleteConnectionProfile(id: string): Promise<void> {
  return invoke("delete_connection_profile", { id });
}

// --- History & Saved Queries ---

export async function getQueryHistory(
  limit?: number
): Promise<QueryHistoryEntry[]> {
  return invoke("get_query_history", { limit });
}

export async function clearQueryHistory(): Promise<void> {
  return invoke("clear_query_history");
}

export async function saveQuery(
  name: string,
  query: string,
  connectionId?: string
): Promise<string> {
  return invoke("save_query", { name, query, connectionId });
}

export async function getSavedQueries(
  connectionId?: string
): Promise<SavedQuery[]> {
  return invoke("get_saved_queries", { connectionId });
}

export async function deleteSavedQuery(id: string): Promise<void> {
  return invoke("delete_saved_query", { id });
}

// --- Structure ---

export async function getTableColumns(
  connectionId: string,
  table: string,
  schema?: string
): Promise<StructureNode[]> {
  return invoke("get_table_columns", { connectionId, table, schema });
}

// --- Export ---

export async function exportToCsv(
  connectionId: string,
  query: string,
  filePath: string
): Promise<number> {
  return invoke("export_to_csv", { connectionId, query, filePath });
}

export async function exportToJson(
  connectionId: string,
  query: string,
  filePath: string
): Promise<number> {
  return invoke("export_to_json", { connectionId, query, filePath });
}
