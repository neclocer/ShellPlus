// Токены дизайна. Один набор CSS-переменных на все окна: тема меняет всё сразу.
import { useEffect, useRef, useState } from "react";
import { on } from "./ipc";
import { useApp } from "./store";
import type { Config } from "./types";

type Mode = "light" | "dark";

interface Palette {
  panel: string; // rgb без альфы
  panelSolid: string;
  text: string;
  dim: string;
  line: string;
  hi: string;
  glow: number;
}

const PRESETS: Record<string, Record<Mode, Palette>> = {
  glass: {
    dark: { panel: "20 20 28", panelSolid: "#16161e", text: "#f4f4f8", dim: "rgba(244,244,248,.58)", line: "rgba(255,255,255,.09)", hi: "rgba(255,255,255,.22)", glow: 0.35 },
    light: { panel: "250 250 253", panelSolid: "#f6f6fa", text: "#15151c", dim: "rgba(21,21,28,.55)", line: "rgba(0,0,0,.08)", hi: "rgba(255,255,255,.9)", glow: 0.25 },
  },
  graphite: {
    dark: { panel: "34 34 38", panelSolid: "#222226", text: "#ececf0", dim: "rgba(236,236,240,.55)", line: "rgba(255,255,255,.07)", hi: "rgba(255,255,255,.12)", glow: 0.15 },
    light: { panel: "228 228 232", panelSolid: "#e4e4e8", text: "#1b1b20", dim: "rgba(27,27,32,.55)", line: "rgba(0,0,0,.09)", hi: "rgba(255,255,255,.7)", glow: 0.12 },
  },
  neon: {
    dark: { panel: "10 8 24", panelSolid: "#0a0818", text: "#f5f3ff", dim: "rgba(245,243,255,.6)", line: "rgba(167,139,250,.18)", hi: "rgba(196,181,253,.35)", glow: 0.75 },
    light: { panel: "247 245 255", panelSolid: "#f7f5ff", text: "#1e1638", dim: "rgba(30,22,56,.55)", line: "rgba(124,92,255,.2)", hi: "rgba(255,255,255,.95)", glow: 0.45 },
  },
};

export const PRESET_LIST = [
  { id: "glass", name: "Стекло", desc: "прозрачные панели с сильным размытием" },
  { id: "graphite", name: "Графит", desc: "плотный матовый материал, почти без прозрачности" },
  { id: "neon", name: "Неон", desc: "тёмная основа и светящийся акцент" },
] as const;

function parseHM(s: string): number {
  const [h, m] = (s || "0:0").split(":").map((x) => parseInt(x, 10) || 0);
  return h * 60 + m;
}

export function resolveMode(g: Config["general"]): Mode {
  if (g.theme === "light" || g.theme === "dark") return g.theme;
  if (g.theme === "time") {
    const now = new Date();
    const m = now.getHours() * 60 + now.getMinutes();
    const lf = parseHM(g.light_from);
    const df = parseHM(g.dark_from);
    return m >= lf && m < df ? "light" : "dark";
  }
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h.padEnd(6, "0");
  const n = parseInt(full.slice(0, 6), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function applyTheme(g: Config["general"], coverAccent: string | null, opts: { animateFrom?: { x: number; y: number } } = {}) {
  const mode = resolveMode(g);
  const preset = PRESETS[g.preset] ?? PRESETS.glass;
  const p = preset[mode];
  const accent = g.accent_from_cover && coverAccent ? coverAccent : g.accent || "#7c5cff";
  const [r, gg, b] = hexToRgb(accent);
  const root = document.documentElement;
  const apply = () => {
    const s = root.style;
    s.setProperty("--panel-rgb", p.panel);
    s.setProperty("--panel-a", String(g.preset === "graphite" ? Math.max(0.9, g.opacity) : g.opacity));
    s.setProperty("--panel-solid", p.panelSolid);
    s.setProperty("--text", p.text);
    s.setProperty("--dim", p.dim);
    s.setProperty("--line", p.line);
    s.setProperty("--hi", p.hi);
    s.setProperty("--glow", String(p.glow));
    s.setProperty("--blur", `${g.preset === "graphite" ? Math.min(8, g.blur) : g.blur}px`);
    s.setProperty("--accent", accent);
    s.setProperty("--accent-rgb", `${r} ${gg} ${b}`);
    s.setProperty("--font", `"${g.font}", "Segoe UI Variable Text", "Segoe UI", Inter, system-ui, sans-serif`);
    root.dataset.mode = mode;
    root.dataset.preset = g.preset;
  };
  const prevMode = root.dataset.mode;
  const doc = document as Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void> } };
  // Смена темы: круг новой темы расходится от курсора (400 мс).
  if (opts.animateFrom && prevMode && prevMode !== mode && doc.startViewTransition && !reducedMotion(g)) {
    const { x, y } = opts.animateFrom;
    const rad = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    const t = doc.startViewTransition(apply);
    t.ready
      .then(() => {
        document.documentElement.animate(
          { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${rad}px at ${x}px ${y}px)`] },
          { duration: 400, easing: "cubic-bezier(.2,.8,.2,1)", pseudoElement: "::view-transition-new(root)" },
        );
      })
      .catch(() => {});
  } else {
    apply();
  }
}

export function reducedMotion(g: Config["general"] | undefined): boolean {
  if (!g) return false;
  if (g.reduce_motion === "on") return true;
  if (g.reduce_motion === "off") return false;
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

const lastPointer = { x: innerWidth / 2, y: innerHeight / 2 };
window.addEventListener("pointermove", (e) => {
  lastPointer.x = e.clientX;
  lastPointer.y = e.clientY;
});

/** Применяет тему из конфига и следит за её изменением. */
export function useThemeSync() {
  const general = useApp((s) => s.config?.general);
  const cover = useApp((s) => s.coverAccent);
  const first = useRef(true);
  // Примерка темы из галереи: окно настроек шлёт событие, остров и колесо сразу перекрашиваются.
  const [preview, setPreview] = useState<{ preset: string } | null>(null);
  useEffect(() => {
    const un = on<{ preset: string } | null>("theme://preview", setPreview);
    return () => {
      un.then((f) => f());
    };
  }, []);
  useEffect(() => {
    if (!general) return;
    const g = preview ? { ...general, preset: preview.preset as Config["general"]["preset"] } : general;
    applyTheme(g, cover, first.current || preview ? {} : { animateFrom: { ...lastPointer } });
    first.current = false;
    if (general.theme === "system" || general.theme === "time") {
      const mq = window.matchMedia("(prefers-color-scheme: light)");
      const re = () => applyTheme(g, cover);
      mq.addEventListener("change", re);
      const t = setInterval(re, 60_000);
      return () => {
        mq.removeEventListener("change", re);
        clearInterval(t);
      };
    }
  }, [general, cover, preview]);
}
