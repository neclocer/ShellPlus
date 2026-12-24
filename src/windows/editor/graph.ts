// Операции над деревом колеса для редактора-паутины.
import type { Action, ActionType, Wheel, WheelItem } from "../../lib/types";
import { uid } from "../../lib/util";
import { ring1Angles } from "../../components/RadialWheel";

export const HUB = "hub";
export const MAX_PER_RING = 12;

export interface Located {
  item: WheelItem;
  /** null — узел на верхнем уровне колеса, "loose" — не привязан */
  parent: WheelItem | null | "loose";
  index: number;
  depth: number;
}

export function walk(items: WheelItem[], fn: (it: WheelItem, parent: WheelItem | null, depth: number, index: number) => void, parent: WheelItem | null = null, depth = 1) {
  items.forEach((it, i) => {
    fn(it, parent, depth, i);
    if (it.children?.length) walk(it.children, fn, it, depth + 1);
  });
}

export function find(w: Wheel, id: string): Located | null {
  let res: Located | null = null;
  walk(w.items, (it, parent, depth, index) => {
    if (it.id === id) res = { item: it, parent, index, depth };
  });
  if (res) return res;
  walk(w.loose ?? [], (it, parent, depth, index) => {
    if (it.id === id) res = { item: it, parent: parent ?? "loose", index, depth };
  });
  return res;
}

export function clone<T>(v: T): T {
  return structuredClone(v);
}

/** Убирает узел (вместе с поддеревом) отовсюду и возвращает его. */
export function detach(w: Wheel, id: string): WheelItem | null {
  let found: WheelItem | null = null;
  const rm = (list: WheelItem[]): WheelItem[] =>
    list.filter((it) => {
      if (it.id === id) {
        found = it;
        return false;
      }
      if (it.children) it.children = rm(it.children);
      return true;
    });
  w.items = rm(w.items);
  w.loose = rm(w.loose ?? []);
  return found;
}

export function isAncestor(w: Wheel, ancestorId: string, id: string): boolean {
  const a = find(w, ancestorId);
  if (!a) return false;
  let hit = false;
  walk(a.item.children ?? [], (it) => {
    if (it.id === id) hit = true;
  });
  return hit;
}

export function canConnect(w: Wheel, source: string, target: string): boolean {
  if (target === HUB || source === target) return false;
  if (source !== HUB) {
    const s = find(w, source);
    if (!s || s.item.action.type !== "submenu") return false;
    if (isAncestor(w, target, source)) return false;
  }
  return !!find(w, target);
}

/** Угол точки относительно центра: 0 — вверх, по часовой. */
export function angleOf(cx: number, cy: number, x: number, y: number) {
  let a = (Math.atan2(x - cx, -(y - cy)) * 180) / Math.PI;
  if (a < 0) a += 360;
  return a;
}

const NODE = 76;
const HUB_SIZE = 116;

export function center(it: { ui?: { x: number; y: number } } | undefined, size = NODE) {
  const p = it?.ui ?? { x: 0, y: 0 };
  return { x: p.x + size / 2, y: p.y + size / 2 };
}

export function hubCenter(w: Wheel) {
  return center(w, HUB_SIZE);
}

/** Порядок секторов по кругу = порядок узлов по углу вокруг родителя. */
export function sortByAngle(w: Wheel) {
  const sortList = (list: WheelItem[], c: { x: number; y: number }) => {
    list.sort((a, b) => {
      const ca = center(a), cb = center(b);
      return angleOf(c.x, c.y, ca.x, ca.y) - angleOf(c.x, c.y, cb.x, cb.y);
    });
  };
  sortList(w.items, hubCenter(w));
  walk(w.items, (it) => {
    if (it.children?.length) sortList(it.children, center(it));
  });
}

/** Раскладывает узлы без позиций по кругу вокруг родителя. */
export function layoutMissing(w: Wheel) {
  if (!w.ui) w.ui = { x: -HUB_SIZE / 2, y: -HUB_SIZE / 2 };
  const hc = hubCenter(w);
  const top = ring1Angles(w.items.length);
  w.items.forEach((it, i) => {
    if (!it.ui) {
      const a = ((top[i].center - 90) * Math.PI) / 180;
      it.ui = { x: hc.x + Math.cos(a) * 250 - NODE / 2, y: hc.y + Math.sin(a) * 250 - NODE / 2 };
    }
  });
  walk(w.items, (it) => {
    const kids = it.children ?? [];
    if (!kids.length) return;
    const pc = center(it);
    const base = angleOf(hc.x, hc.y, pc.x, pc.y);
    const span = Math.min(40, 200 / kids.length);
    kids.forEach((k, i) => {
      if (k.ui) return;
      const deg = base - (span * (kids.length - 1)) / 2 + i * span;
      const a = ((deg - 90) * Math.PI) / 180;
      k.ui = { x: pc.x + Math.cos(a) * 190 - NODE / 2, y: pc.y + Math.sin(a) * 190 - NODE / 2 };
    });
  });
  (w.loose ?? []).forEach((it, i) => {
    if (!it.ui) it.ui = { x: hc.x + 420, y: hc.y - 200 + i * 100 };
  });
}

export const ACTION_TYPES: { type: ActionType; label: string; icon: string; defaultIcon: string }[] = [
  { type: "launch", label: "Программа", icon: "AppWindow", defaultIcon: "lucide:AppWindow" },
  { type: "open", label: "Папка или файл", icon: "FolderOpen", defaultIcon: "lucide:Folder" },
  { type: "url", label: "Сайт", icon: "Globe", defaultIcon: "lucide:Globe" },
  { type: "hotkey", label: "Сочетание клавиш", icon: "Keyboard", defaultIcon: "lucide:Keyboard" },
  { type: "text", label: "Ввести текст", icon: "Type", defaultIcon: "lucide:Type" },
  { type: "script", label: "Скрипт", icon: "SquareTerminal", defaultIcon: "lucide:SquareTerminal" },
  { type: "server_command", label: "Команда на сервере", icon: "Server", defaultIcon: "lucide:Server" },
  { type: "builtin", label: "Действие программы", icon: "Sparkles", defaultIcon: "lucide:Sparkles" },
  { type: "chain", label: "Цепочка", icon: "Workflow", defaultIcon: "lucide:Workflow" },
  { type: "submenu", label: "Подменю", icon: "Network", defaultIcon: "lucide:Layers" },
];

export function defaultAction(type: ActionType): Action {
  switch (type) {
    case "launch":
      return { type, path: "", args: "", admin: false };
    case "open":
      return { type, path: "" };
    case "url":
      return { type, url: "" };
    case "hotkey":
      return { type, keys: "" };
    case "text":
      return { type, text: "" };
    case "script":
      return { type, shell: "powershell", code: "", hidden: true };
    case "server_command":
      return { type, server: "", command: "", show_output: true };
    case "builtin":
      return { type, name: "media_toggle" };
    case "chain":
      return { type, steps: [] };
    case "submenu":
      return { type };
    default:
      return { type: "none" };
  }
}

export function newItem(type: ActionType | "none", pos?: { x: number; y: number }): WheelItem {
  const meta = ACTION_TYPES.find((t) => t.type === type);
  return {
    id: uid("i"),
    label: meta?.label ?? "Новое действие",
    icon: meta?.defaultIcon ?? "lucide:Circle",
    action: type === "none" ? { type: "none" } : defaultAction(type),
    children: type === "submenu" ? [] : undefined,
    ui: pos ? { x: pos.x - NODE / 2, y: pos.y - NODE / 2 } : undefined,
  };
}

/** Проверка колеса: что стоит поправить. */
export function problems(w: Wheel): Map<string, string> {
  const res = new Map<string, string>();
  if (w.items.length > MAX_PER_RING) res.set(HUB, `Больше ${MAX_PER_RING} секторов на кольце`);
  walk(w.items, (it, parent, depth) => {
    if (it.children && it.children.length > MAX_PER_RING) res.set(it.id, `Больше ${MAX_PER_RING} секторов в подменю`);
    if (it.action.type === "submenu" && depth > 1) res.set(it.id, "Колесо показывает только одно вложенное кольцо");
    if (it.action.type === "submenu" && (it.children?.length ?? 0) === 0) res.set(it.id, "Подменю пустое: протяни нити к действиям");
    const a = it.action;
    const empty =
      (a.type === "launch" && !a.path) ||
      (a.type === "open" && !a.path) ||
      (a.type === "url" && !a.url) ||
      (a.type === "hotkey" && !a.keys) ||
      (a.type === "script" && !a.code) ||
      (a.type === "server_command" && (!a.server || !a.command)) ||
      (a.type === "chain" && a.steps.length === 0) ||
      a.type === "none";
    if (empty) res.set(it.id, "Действие не настроено");
    void parent;
  });
  return res;
}

export { NODE, HUB_SIZE };
