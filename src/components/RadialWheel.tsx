// Круговое меню: внутреннее кольцо секторов и второе кольцо подменю снаружи.
// Используется и в настоящем колесе, и в живом превью редактора.
import { AnimatePresence, motion } from "framer-motion";
import type { WheelItem } from "../lib/types";
import { Icon } from "./Icon";
import "./wheel.css";

export const R_HUB = 54;
export const R1_IN = 66;
export const R1_OUT = 170;
export const R2_IN = 178;
export const R2_OUT = 262;

/** Угол в градусах: 0 — вверх, по часовой стрелке. */
export function ring1Angles(n: number): { center: number; span: number }[] {
  const span = 360 / Math.max(n, 1);
  return Array.from({ length: n }, (_, i) => ({ center: i * span, span }));
}

export function ring2Angles(parentAngle: number, m: number): { center: number; span: number }[] {
  const span = m <= 1 ? 44 : Math.min(44, 330 / m);
  const start = parentAngle - (span * (m - 1)) / 2;
  return Array.from({ length: m }, (_, i) => ({ center: start + i * span, span }));
}

function polar(cx: number, cy: number, r: number, deg: number) {
  const a = ((deg - 90) * Math.PI) / 180;
  return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
}

export function sectorPath(cx: number, cy: number, r0: number, r1: number, a0: number, a1: number): string {
  if (a1 - a0 >= 359.9) {
    // Полное кольцо (одна кнопка в колесе)
    return `M ${cx} ${cy - r1} A ${r1} ${r1} 0 1 1 ${cx - 0.01} ${cy - r1} Z M ${cx} ${cy - r0} A ${r0} ${r0} 0 1 0 ${cx + 0.01} ${cy - r0} Z`;
  }
  const [x0, y0] = polar(cx, cy, r1, a0);
  const [x1, y1] = polar(cx, cy, r1, a1);
  const [x2, y2] = polar(cx, cy, r0, a1);
  const [x3, y3] = polar(cx, cy, r0, a0);
  const large = a1 - a0 > 180 ? 1 : 0;
  return `M ${x0} ${y0} A ${r1} ${r1} 0 ${large} 1 ${x1} ${y1} L ${x2} ${y2} A ${r0} ${r0} 0 ${large} 0 ${x3} ${y3} Z`;
}

/** Что под курсором: индекс в первом кольце и (если открыто подменю) во втором. */
export function hitTest(
  items: WheelItem[],
  openSub: number | null,
  dx: number,
  dy: number,
): { ring: 0 | 1 | 2; index: number } {
  const dist = Math.hypot(dx, dy);
  let ang = (Math.atan2(dy, dx) * 180) / Math.PI + 90;
  if (ang < 0) ang += 360;
  if (dist < R_HUB - 8 || items.length === 0) return { ring: 0, index: -1 };
  const a1 = ring1Angles(items.length);
  const diff = (a: number, b: number) => {
    let d = ((a - b) % 360 + 540) % 360 - 180;
    return Math.abs(d);
  };
  if (openSub !== null && dist > R1_OUT - 4) {
    const kids = items[openSub]?.children ?? [];
    const a2 = ring2Angles(a1[openSub].center, kids.length);
    const k = a2.findIndex((s) => diff(ang, s.center) <= s.span / 2);
    if (k >= 0) return { ring: 2, index: k };
  }
  // Направление важнее расстояния: дальше кольца тоже выбирает сектор (жест «бросок»).
  const i = a1.findIndex((s) => diff(ang, s.center) <= s.span / 2);
  return { ring: 1, index: i };
}

interface Props {
  items: WheelItem[];
  cx: number;
  cy: number;
  name: string;
  accent?: string;
  hover: { ring: number; index: number };
  openSub: number | null;
  /** Превью в редакторе: без задержек появления и без центра-подсказки */
  preview?: boolean;
  onItemClick?: (ring: 1 | 2, index: number) => void;
  hint?: string;
}

export function RadialWheel({ items, cx, cy, name, hover, openSub, preview, onItemClick, hint }: Props) {
  const a1 = ring1Angles(items.length);
  const sub = openSub !== null ? items[openSub] : null;
  const kids = sub?.children ?? [];
  const a2 = sub ? ring2Angles(a1[openSub!].center, kids.length) : [];
  const hovered: WheelItem | null =
    hover.ring === 1 ? items[hover.index] ?? null : hover.ring === 2 ? kids[hover.index] ?? null : null;
  const origin = { transformOrigin: `${cx}px ${cy}px`, transformBox: "view-box" as const };
  const gap = items.length > 1 ? 1.2 : 0;
  const size = (R2_OUT + 40) * 2;

  const sector = (it: WheelItem, i: number, a: { center: number; span: number }, ring: 1 | 2) => {
    const isHover = hover.ring === ring && hover.index === i;
    const isOpen = ring === 1 && openSub === i;
    const [r0, r1] = ring === 1 ? [R1_IN, R1_OUT] : [R2_IN, R2_OUT];
    const color = it.color || "var(--accent)";
    const d = sectorPath(cx, cy, r0, r1, a.center - a.span / 2 + gap / 2, a.center + a.span / 2 - gap / 2);
    return (
      <motion.g
        key={(ring === 2 ? "s" : "") + it.id}
        style={origin}
        initial={preview ? false : { opacity: 0, scale: 0.4 }}
        animate={{ opacity: 1, scale: isHover ? 1.08 : 1 }}
        exit={{ opacity: 0, scale: 0.7, transition: { duration: 0.1 } }}
        transition={{
          scale: { type: "spring", stiffness: 520, damping: isHover ? 26 : 30, delay: preview || isHover ? 0 : i * 0.02 },
          opacity: { duration: 0.12, delay: preview ? 0 : i * 0.02 },
        }}
        onClick={() => onItemClick?.(ring, i)}
        className="w-sector"
      >
        <path d={d} className={"w-seg" + (isHover ? " hover" : "") + (isOpen ? " open" : "")} style={{ ["--c" as string]: color }} />
      </motion.g>
    );
  };

  const label = (it: WheelItem, i: number, a: { center: number }, ring: 1 | 2) => {
    const r = ring === 1 ? (R1_IN + R1_OUT) / 2 : (R2_IN + R2_OUT) / 2;
    const [x, y] = polar(cx, cy, r, a.center);
    const isHover = hover.ring === ring && hover.index === i;
    return (
      <motion.div
        key={(ring === 2 ? "s" : "") + it.id}
        className={"w-label" + (isHover ? " hover" : "")}
        style={{ left: x, top: y }}
        initial={preview ? false : { opacity: 0, scale: 0.5, x: (cx - x) * 0.6 - 0, y: (cy - y) * 0.6 }}
        animate={{ opacity: 1, scale: isHover ? 1.1 : 1, x: 0, y: 0 }}
        exit={{ opacity: 0, transition: { duration: 0.08 } }}
        transition={{ type: "spring", stiffness: 520, damping: 30, delay: preview || isHover ? 0 : i * 0.02 }}
      >
        <span className="w-icon" style={it.color ? { color: it.color } : undefined}>
          <Icon icon={it.icon || "lucide:Circle"} size={ring === 1 ? 26 : 22} />
        </span>
        <span className="w-text">{it.label}</span>
        {it.action.type === "submenu" && <span className="w-more" />}
      </motion.div>
    );
  };

  return (
    <div className="radial" style={{ width: "100%", height: "100%" }}>
      <svg className="radial-svg" width="100%" height="100%" style={{ overflow: "visible" }}>
        <defs>
          <filter id="wglow" x="-50%" y="-50%" width="200%" height="200%">
            <feGaussianBlur stdDeviation="8" />
          </filter>
        </defs>
        <AnimatePresence>
          {items.map((it, i) => sector(it, i, a1[i], 1))}
          {kids.map((it, i) => sector(it, i, a2[i], 2))}
        </AnimatePresence>
        <motion.circle
          cx={cx}
          cy={cy}
          r={R_HUB}
          className="w-hub"
          style={origin}
          initial={preview ? false : { scale: 0.3, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{ type: "spring", stiffness: 600, damping: 30 }}
        />
      </svg>
      <AnimatePresence>
        {items.map((it, i) => label(it, i, a1[i], 1))}
        {kids.map((it, i) => label(it, i, a2[i], 2))}
      </AnimatePresence>
      <div className="w-center" style={{ left: cx, top: cy, width: R_HUB * 2 - 12 }}>
        {hovered ? (
          <span className="w-center-text">{hovered.label}</span>
        ) : (
          <span className="w-center-text dim">{items.length === 0 ? (preview ? "Пусто" : "Колесо пустое") : name}</span>
        )}
        {!preview && items.length === 0 && hint && <span className="w-center-hint">{hint}</span>}
      </div>
      <div style={{ position: "absolute", width: size, height: size, left: cx - size / 2, top: cy - size / 2, pointerEvents: "none" }} />
    </div>
  );
}
