import { BaseEdge, Handle, Position, useInternalNode, type EdgeProps, type NodeProps, type Node, type Edge } from "@xyflow/react";
import { memo } from "react";
import { Icon, L } from "../../components/Icon";
import type { WheelItem } from "../../lib/types";

export type ItemNodeData = { item: WheelItem; problem?: string; loose?: boolean; dim?: boolean };
export type HubNodeData = { name: string; hotkey: string; count: number; problem?: string; color?: string };
export type ItemNode = Node<ItemNodeData, "item">;
export type HubNode = Node<HubNodeData, "hub">;
export type ThreadEdge = Edge<{ hot?: boolean }, "thread">;

export const ItemNodeView = memo(function ItemNodeView({ data, selected }: NodeProps<ItemNode>) {
  const it = data.item;
  const sub = it.action.type === "submenu";
  return (
    <div className={"wn" + (selected ? " sel" : "") + (sub ? " sub" : "") + (data.loose ? " loose" : "")} style={{ ["--c" as string]: it.color || "var(--accent)" }}>
      <Handle type="target" position={Position.Top} className="wn-target" isConnectableStart={false} />
      <div className="wn-circle">
        <Icon icon={it.icon || "lucide:Circle"} size={28} />
        {data.problem && (
          <span className="wn-warn" title={data.problem}>
            <L name="TriangleAlert" size={12} />
          </span>
        )}
      </div>
      <div className="wn-label">{it.label || "Без подписи"}</div>
      {sub && <Handle type="source" position={Position.Right} className="wn-source" title="Тяни нить к действию" />}
    </div>
  );
});

export const HubNodeView = memo(function HubNodeView({ data, selected }: NodeProps<HubNode>) {
  return (
    <div className={"wn hub" + (selected ? " sel" : "")} style={{ ["--c" as string]: data.color || "var(--accent)" }}>
      <div className="wn-circle hub">
        <div className="hub-ring" />
        <L name="Command" size={30} />
        <div className="hub-name">{data.name}</div>
        {data.hotkey && <div className="kbd" style={{ height: 18, fontSize: 10.5 }}>{data.hotkey}</div>}
        {data.problem && (
          <span className="wn-warn" title={data.problem}>
            <L name="TriangleAlert" size={12} />
          </span>
        )}
      </div>
      <Handle type="source" position={Position.Right} className="wn-source" title="Тяни нить к действию" />
    </div>
  );
});

/** Нить: мягкая кривая от центра к центру со светящимся следом и бегущим огоньком. */
export const ThreadEdgeView = memo(function ThreadEdgeView(p: EdgeProps<ThreadEdge>) {
  const s = useInternalNode(p.source);
  const t = useInternalNode(p.target);
  if (!s || !t) return null;
  const sw = s.measured.width ?? 76, sh = s.measured.height ?? 76;
  const tw = t.measured.width ?? 76, th = t.measured.height ?? 76;
  // Центр круга узла: круг сверху, подпись под ним.
  const sr = s.type === "hub" ? sw / 2 : 38;
  const tr = 38;
  const sx = s.internals.positionAbsolute.x + sw / 2;
  const sy = s.internals.positionAbsolute.y + (s.type === "hub" ? sh / 2 : sr);
  const tx = t.internals.positionAbsolute.x + tw / 2;
  const ty = t.internals.positionAbsolute.y + tr;
  const dx = tx - sx, dy = ty - sy;
  const len = Math.max(1, Math.hypot(dx, dy));
  const ux = dx / len, uy = dy / len;
  const x0 = sx + ux * (sr + 2), y0 = sy + uy * (sr + 2);
  const x1 = tx - ux * (tr + 4), y1 = ty - uy * (tr + 4);
  // Лёгкий изгиб перпендикулярно нити.
  const bend = Math.min(40, len * 0.12);
  const mx = (x0 + x1) / 2 - uy * bend, my = (y0 + y1) / 2 + ux * bend;
  const path = `M ${x0} ${y0} Q ${mx} ${my} ${x1} ${y1}`;
  void th;
  return (
    <g className={"thread" + (p.selected ? " sel" : "") + (p.data?.hot ? " hot" : "")}>
      <path d={path} className="thread-glow" />
      <BaseEdge id={p.id} path={path} className="thread-line" interactionWidth={18} />
      <path d={path} className="thread-run" />
    </g>
  );
});

export const nodeTypes = { item: ItemNodeView, hub: HubNodeView };
export const edgeTypes = { thread: ThreadEdgeView };
