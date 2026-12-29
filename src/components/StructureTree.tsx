// Database structure tree — lazy-loaded schema/table/collection browser.
// Click a table to expand columns. Double-click to generate SELECT query.

import { createSignal, createResource, For, Show } from "solid-js";
import * as api from "../api";
import type { StructureNode } from "../types";

interface Props {
  connectionId: string | null;
  onGenerateQuery?: (query: string) => void;
}

export function StructureTree(props: Props) {
  const [nodes] = createResource(
    () => props.connectionId,
    async (connId) => {
      if (!connId) return [];
      return api.listStructures(connId);
    }
  );

  return (
    <div class="structure-tree">
      <Show when={props.connectionId} fallback={<p class="empty-state">Connect to browse</p>}>
        <Show when={!nodes.loading} fallback={<p class="empty-state">Loading...</p>}>
          <For each={nodes() || []} fallback={<p class="empty-state">Empty</p>}>
            {(node) => (
              <TreeNode
                connectionId={props.connectionId!}
                node={node}
                depth={0}
                onGenerateQuery={props.onGenerateQuery}
              />
            )}
          </For>
        </Show>
      </Show>
    </div>
  );
}

function TreeNode(props: {
  connectionId: string;
  node: StructureNode;
  depth: number;
  parentSchema?: string;
  onGenerateQuery?: (query: string) => void;
}) {
  const [expanded, setExpanded] = createSignal(false);
  const [children, setChildren] = createSignal<StructureNode[]>([]);

  const expandable = () =>
    props.node.kind === "Schema" ||
    props.node.kind === "Database" ||
    props.node.kind === "Table" ||
    props.node.kind === "View";

  const icon = () => {
    switch (props.node.kind) {
      case "Database": return "\u{1F5C3}";
      case "Schema": return "\u{1F4C1}";
      case "Table": return "\u25A6";
      case "View": return "\u{1F441}";
      case "Collection": return "\u{1F4DA}";
      case "Index": return "\u{1F50D}";
      case "Column": return props.node.is_primary ? "\u{1F511}" : "\u2502";
      default: return "\u2022";
    }
  };

  async function toggle() {
    if (!expandable()) return;
    if (expanded()) {
      setExpanded(false);
      return;
    }
    try {
      let nodes: StructureNode[];
      if (props.node.kind === "Table" || props.node.kind === "View") {
        nodes = await api.getTableColumns(
          props.connectionId,
          props.node.name,
          props.parentSchema
        );
      } else {
        nodes = await api.listStructures(props.connectionId, props.node.name);
      }
      setChildren(nodes);
      setExpanded(true);
    } catch (e) {
      console.error("Failed to expand:", e);
    }
  }

  function handleDoubleClick() {
    if ((props.node.kind === "Table" || props.node.kind === "View") && props.onGenerateQuery) {
      const name = props.parentSchema
        ? `${props.parentSchema}.${props.node.name}`
        : props.node.name;
      props.onGenerateQuery(`SELECT * FROM ${name} LIMIT 100`);
    }
  }

  return (
    <>
      <div
        class="tree-node"
        style={{ "padding-left": `${props.depth * 16 + 8}px` }}
        onClick={toggle}
        onDblClick={handleDoubleClick}
        title={props.node.kind === "Column" ? `${props.node.data_type}${props.node.nullable ? " (nullable)" : ""}` : props.node.name}
      >
        <span class="tree-icon">{icon()}</span>
        <span class="tree-label">
          {props.node.name}
          {props.node.kind === "Column" && (
            <span class="tree-col-type"> {(props.node as any).data_type}</span>
          )}
        </span>
        <Show when={expandable()}>
          <span class="tree-arrow">{expanded() ? "\u25BE" : "\u25B8"}</span>
        </Show>
      </div>
      <Show when={expanded()}>
        <For each={children()}>
          {(child) => (
            <TreeNode
              connectionId={props.connectionId}
              node={child}
              depth={props.depth + 1}
              parentSchema={props.node.kind === "Schema" ? props.node.name : props.parentSchema}
              onGenerateQuery={props.onGenerateQuery}
            />
          )}
        </For>
      </Show>
    </>
  );
}
