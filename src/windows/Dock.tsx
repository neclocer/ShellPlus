import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion, useMotionValue, useSpring, useTransform, type MotionValue } from "framer-motion";
import { forwardRef, useEffect, useMemo, useRef, useState } from "react";
import { Icon, L } from "../components/Icon";
import { useHitRects } from "../lib/hit";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore, useApp } from "../lib/store";
import type { PinnedApp } from "../lib/types";
import { useNow } from "../lib/util";
import "./dock.css";
import { ModHost } from "../components/ModHost";

interface WinInfo {
  hwnd: number;
  title: string;
  exe: string;
  aumid?: string | null;
  minimized: boolean;
  active: boolean;
}

interface DockItem {
  key: string;
  label: string;
  path: string;
  icon?: string;
  pinned: boolean;
  windows: WinInfo[];
  pinIndex?: number;
  aumid?: string | null;
}

const iconCache = new Map<string, string | null>();
function useAppIcon(path: string, hwnd?: number, aumid?: string | null) {
  const k = (path + "|" + (aumid ?? "")).toLowerCase();
  const [src, setSrc] = useState<string | null>(iconCache.get(k) ?? null);
  useEffect(() => {
    if (iconCache.has(k)) return setSrc(iconCache.get(k) ?? null);
    let alive = true;
    const load = () =>
      invoke<string | null>("app_icon", { path, hwnd: hwnd ?? null, aumid: aumid ?? null }).then((s) => {
        if (s) iconCache.set(k, s);
        if (alive) setSrc(s);
      });
    load();
    return () => {
      alive = false;
    };
  }, [k, hwnd]);
  return src;
}

const exeName = (p: string) => p.split(/[\\/]/).pop()?.replace(/\.exe$/i, "") ?? p;

export default function Dock() {
  const dock = useApp((s) => s.config?.dock);
  const [wins, setWins] = useState<WinInfo[]>([]);
  const [covered, setCovered] = useState(false);
  const [hover, setHover] = useState(false);
  const [menu, setMenu] = useState<{ item: DockItem; x: number } | null>(null);
  const [tipKey, setTipKey] = useState<string | null>(null);
  const barRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  const [pop, setPop] = useState<null | "volume" | "calendar">(null);
  const [preview, setPreview] = useState<{ item: DockItem; x: number } | null>(null);
  const previewRef = useRef<HTMLDivElement>(null);
  const pvTimer = useRef<{ open?: number; close?: number }>({});
  const hoverIcon = (it: DockItem, on: boolean, x: number) => {
    clearTimeout(pvTimer.current.open);
    clearTimeout(pvTimer.current.close);
    if (on && dock?.previews !== false && it.windows.length > 0 && !menu) {
      pvTimer.current.open = window.setTimeout(() => setPreview({ item: it, x }), preview ? 60 : 420);
    } else if (!on) {
      pvTimer.current.close = window.setTimeout(() => setPreview(null), 260);
    }
  };
  const mouseX = useMotionValue(Infinity);

  useEffect(() => {
    startStore().then(() => api.windowReady());
    const un = on<boolean>("dock://covered", setCovered);
    return () => {
      un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (!dock?.show_running) return setWins([]);
    const load = () => invoke<WinInfo[]>("dock_windows").then((w) => setWins(w ?? [])).catch(() => {});
    load();
    const t = setInterval(load, 1500);
    return () => clearInterval(t);
  }, [dock?.show_running]);

  const items: DockItem[] = useMemo(() => {
    const pinned = dock?.pinned ?? [];
    const out: DockItem[] = pinned.map((p, i) => ({
      key: "p" + i + p.path,
      label: p.label,
      path: p.path,
      icon: p.icon,
      pinned: true,
      pinIndex: i,
      windows: wins.filter((w) => w.exe.toLowerCase() === p.path.toLowerCase()),
    }));
    const used = new Set(pinned.map((p) => p.path.toLowerCase()));
    const groups = new Map<string, WinInfo[]>();
    for (const w of wins) {
      const exe = w.exe.toLowerCase();
      if (exe && used.has(exe)) continue;
      const k = exe.endsWith("\\applicationframehost.exe") && w.aumid ? "aumid:" + w.aumid : exe || (w.aumid ? "aumid:" + w.aumid : "hwnd:" + w.hwnd);
      groups.set(k, [...(groups.get(k) ?? []), w]);
    }
    for (const [k, ws] of groups) {
      const byExe = !k.startsWith("aumid:") && !k.startsWith("hwnd:");
      out.push({ key: "r" + k, label: byExe ? exeName(ws[0].exe) : ws[0].title || exeName(ws[0].exe), path: byExe ? ws[0].exe : "", aumid: ws[0].aumid, pinned: false, windows: ws });
    }
    return out;
  }, [dock?.pinned, wins]);

  const hidden = !!dock?.autohide && covered && !hover && !menu && !pop && !preview;
  useHitRects([barRef, menuRef, popRef, previewRef], 6, hidden ? [[0, window.innerHeight - 6, window.innerWidth, 6]] : [], !hidden);

  useEffect(() => {
    let t: ReturnType<typeof setTimeout> | undefined;
    let ht: ReturnType<typeof setTimeout> | undefined;
    const a = on("hit://leave", () => {
      setTipKey(null);
      mouseX.set(Infinity);
      clearTimeout(t);
      clearTimeout(ht);
      ht = setTimeout(() => setHover(false), 500);
      t = setTimeout(() => (setMenu(null), setPop(null), setPreview(null)), 500);
    });
    const b = on("hit://enter", () => (clearTimeout(t), clearTimeout(ht), setHover(true)));
    const c = on("dock://reveal", () => (clearTimeout(ht), setHover(true)));
    const esc = (e: KeyboardEvent) => e.key === "Escape" && (setMenu(null), setPop(null));
    const blur = () => (setMenu(null), setPop(null));
    window.addEventListener("keydown", esc);
    window.addEventListener("blur", blur);
    return () => {
      clearTimeout(t);
      clearTimeout(ht);
      a.then((f) => f());
      b.then((f) => f());
      c.then((f) => f());
      window.removeEventListener("keydown", esc);
      window.removeEventListener("blur", blur);
    };
  }, [mouseX]);

  useEffect(() => {
    if (!inTauri) return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type !== "drop") return;
      const dpr = window.devicePixelRatio || 1;
      const el = document.elementFromPoint(e.payload.position.x / dpr, e.payload.position.y / dpr)?.closest<HTMLElement>("[data-app]");
      if (el?.dataset.app) invoke("open_with", { appPath: el.dataset.app, files: e.payload.paths }).catch(() => {});
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  if (!dock) return null;
  const size = dock.icon_size;

  const savePinned = (pinned: PinnedApp[]) => useApp.getState().patchSection("dock", { pinned });

  return (
    <div className="dock-stage" onMouseLeave={() => (setHover(false), setTipKey(null))} onPointerDown={(e) => e.target === e.currentTarget && setMenu(null)}>
      <ModHost target="dock" />
      <AnimatePresence>
        {menu && (
          <motion.div ref={menuRef} className="dock-menu glass" style={{ left: Math.max(8, Math.min(menu.x, window.innerWidth - 368)) }} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 8 }}>
            <div className="dm-title">{menu.item.label}</div>
            {menu.item.windows.map((w) => (
              <button key={w.hwnd} onClick={() => (invoke("window_activate", { hwnd: w.hwnd }), setMenu(null))}>
                <L name="AppWindow" size={14} /> <span className="ellipsis">{w.title}</span>
              </button>
            ))}
            {menu.item.pinned ? (
              <button onClick={() => (savePinned((dock.pinned ?? []).filter((_, i) => i !== menu.item.pinIndex)), setMenu(null))}>
                <L name="Pin" size={14} /> Открепить
              </button>
            ) : !menu.item.path ? null : (
              <button onClick={() => (savePinned([...(dock.pinned ?? []), { label: menu.item.label, path: menu.item.path }]), setMenu(null))}>
                <L name="Pin" size={14} /> Закрепить
              </button>
            )}
            {menu.item.windows.length > 0 && (
              <button className="danger" onClick={() => (menu.item.windows.forEach((w) => invoke("window_close", { hwnd: w.hwnd })), setMenu(null))}>
                <L name="X" size={14} /> Закрыть {menu.item.windows.length > 1 ? "все окна" : "окно"}
              </button>
            )}
          </motion.div>
        )}
      </AnimatePresence>
      <AnimatePresence>
        {preview && (
          <DockPreview
            key="pv"
            ref={previewRef}
            item={items.find((i) => i.key === preview.item.key) ?? preview.item}
            x={preview.x}
            onEnter={() => clearTimeout(pvTimer.current.close)}
            onLeave={() => (pvTimer.current.close = window.setTimeout(() => setPreview(null), 260))}
            onDone={() => setPreview(null)}
          />
        )}
      </AnimatePresence>
      <motion.div
        ref={barRef}
        className="dock-bar glass"
        onMouseEnter={() => setHover(true)}
        onMouseMove={(e) => mouseX.set(e.clientX)}
        onMouseLeave={() => mouseX.set(Infinity)}
        animate={{ y: hidden ? 120 : 0 }}
        transition={{ type: "spring", stiffness: 400, damping: 34 }}
        style={{ height: size + 22 }}
      >
        {dock.show_start !== false && (
          <>
            <StartButton size={size} />
            <div className="dock-sep" style={{ height: size * 0.8 }} />
          </>
        )}
        {items.map((it) => (
          <DockIcon key={it.key} item={it} size={size} magnify={dock.magnify} mouseX={mouseX} tip={!menu && !preview && tipKey === it.key} onTip={(on, x) => (setTipKey((k) => (on ? it.key : k === it.key ? null : k)), hoverIcon(it, on, x))} onMenu={(x) => (setTipKey(null), setPreview(null), setMenu({ item: it, x }))} onReorder={(from) => {
            if (it.pinIndex === undefined) return;
            const p = [...(dock.pinned ?? [])];
            const [m] = p.splice(from, 1);
            p.splice(it.pinIndex, 0, m);
            savePinned(p);
          }} />
        ))}
        <div className="dock-sep" style={{ height: size * 0.8 }} />
        <SpecialIcon kind="downloads" size={size} magnify={dock.magnify} mouseX={mouseX} tip={!menu && tipKey === "downloads"} onTip={(on) => setTipKey((k) => (on ? "downloads" : k === "downloads" ? null : k))} />
        <SpecialIcon kind="trash" size={size} magnify={dock.magnify} mouseX={mouseX} tip={!menu && tipKey === "trash"} onTip={(on) => setTipKey((k) => (on ? "trash" : k === "trash" ? null : k))} />
        {dock.show_system !== false && (
          <>
            <div className="dock-sep" style={{ height: size * 0.8 }} />
            <SystemZone size={size} seconds={!!dock.show_seconds} popRef={popRef} pop={pop} setPop={(p) => (setTipKey(null), setMenu(null), setPop(p))} />
          </>
        )}
      </motion.div>
    </div>
  );
}

function useMagnify(ref: React.RefObject<HTMLElement | null>, mouseX: MotionValue<number>, size: number, magnify: number) {
  const dist = useTransform(mouseX, (x) => {
    const b = ref.current?.getBoundingClientRect();
    if (!b || !isFinite(x)) return Infinity;
    return x - (b.left + b.width / 2);
  });
  const radius = size * 3;
  const target = useTransform(dist, (d) => size * (1 + (magnify - 1) * Math.max(0, 1 - Math.abs(d) / radius) ** 1.4));
  return useSpring(target, { stiffness: 420, damping: 30, mass: 0.6 });
}

function DockIcon({ item, size, magnify, mouseX, tip, onTip, onMenu, onReorder }: { item: DockItem; size: number; magnify: number; mouseX: MotionValue<number>; tip: boolean; onTip: (on: boolean, x: number) => void; onMenu: (x: number) => void; onReorder: (from: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const w = useMagnify(ref, mouseX, size, magnify);
  const src = useAppIcon(item.path, item.windows[0]?.hwnd, item.aumid ?? item.windows[0]?.aumid);
  const [bounce, setBounce] = useState(0);
  const [vol, setVol] = useState<{ name: string; v: number } | null>(null);
  const volTimer = useRef<number | undefined>(undefined);
  const onWheel = (e: React.WheelEvent) => {
    if (item.windows.length === 0 || useApp.getState().config?.general.wheel_volume === false) return;
    const hint = item.path || item.windows[0]?.exe || item.label;
    invoke<[string, number] | null>("audio_app_step", { hint, delta: e.deltaY < 0 ? 0.05 : -0.05 }).then((r) => {
      if (!r) return;
      setVol({ name: r[0], v: r[1] });
      clearTimeout(volTimer.current);
      volTimer.current = window.setTimeout(() => setVol(null), 1300);
    });
  };
  const click = () => {
    if (item.windows.length === 0) {
      setBounce((b) => b + 1);
      api.runAction({ type: "launch", path: item.path, args: "" }).catch(() => {});
    } else if (item.windows.length === 1) {
      invoke("window_activate", { hwnd: item.windows[0].hwnd });
    } else {
      const act = item.windows.findIndex((x) => x.active);
      invoke("window_activate", { hwnd: item.windows[(act + 1) % item.windows.length].hwnd });
    }
  };
  return (
    <motion.div
      ref={ref}
      className="dock-item"
      data-app={item.path}
      style={{ width: w, height: w }}
      onMouseEnter={() => {
        const b = ref.current?.getBoundingClientRect();
        onTip(true, b ? b.left + b.width / 2 : 0);
      }}
      onMouseLeave={() => onTip(false, 0)}
      onWheel={onWheel}
      onClick={click}
      onContextMenu={(e) => (e.preventDefault(), onMenu(e.clientX - 100))}
    >
      <div
        className="dock-dnd"
        draggable={item.pinned}
        onDragStart={(e) => e.dataTransfer.setData("text/dock-pin", String(item.pinIndex))}
        onDragOver={(e) => e.dataTransfer.types.includes("text/dock-pin") && e.preventDefault()}
        onDrop={(e) => {
          const from = Number(e.dataTransfer.getData("text/dock-pin"));
          if (!isNaN(from)) onReorder(from);
        }}
      />
      <motion.div key={bounce} className="dock-icon" animate={bounce ? { y: [0, -22, 0, -10, 0] } : undefined} transition={{ duration: 0.8, ease: "easeOut" }}>
        {item.icon ? <Icon icon={item.icon} size={size * 0.8} /> : src ? <img src={src} alt="" draggable={false} /> : <span className="dock-letter">{item.label.slice(0, 1)}</span>}
      </motion.div>
      {item.windows.length > 0 && <span className={"dock-dot" + (item.windows.some((x) => x.active) ? " active" : "")} />}
      <AnimatePresence>
        {vol ? (
          <motion.div key="vol" className="dock-tip glass" initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 150 }}>
            <L name={vol.v === 0 ? "VolumeX" : "Volume2"} size={14} />
            <div className="cc-bar" style={{ flex: 1, height: 5 }}><i style={{ width: `${vol.v * 100}%` }} /></div>
            <span className="num">{Math.round(vol.v * 100)}%</span>
          </motion.div>
        ) : tip && (
          <motion.div className="dock-tip glass" initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
            {item.windows.length === 1 ? item.windows[0].title : item.label}
          </motion.div>
        )}
      </AnimatePresence>
    </motion.div>
  );
}

function SpecialIcon({ kind, size, magnify, mouseX, tip, onTip }: { kind: "downloads" | "trash"; size: number; magnify: number; mouseX: MotionValue<number>; tip: boolean; onTip: (on: boolean) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const w = useMagnify(ref, mouseX, size, magnify);
  return (
    <motion.div ref={ref} className="dock-item" style={{ width: w, height: w }} onClick={() => invoke("special_folder", { kind })} onMouseEnter={() => onTip(true)} onMouseLeave={() => onTip(false)}>
      <div className={"dock-icon special " + kind}>
        <L name={kind === "downloads" ? "FolderDown" : "Trash2"} size={size * 0.5} />
      </div>
      <AnimatePresence>{tip && <motion.div className="dock-tip glass" initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>{kind === "downloads" ? "Загрузки" : "Корзина"}</motion.div>}</AnimatePresence>
    </motion.div>
  );
}

function StartButton({ size }: { size: number }) {
  const own = useApp((s) => s.config?.dock.start_launcher !== false);
  return (
    <button
      className="dock-start"
      style={{ width: size, height: size }}
      title={own ? "Поиск программ (правый клик: Пуск Windows)" : "Пуск"}
      onClick={() => (own ? api.runAction({ type: "builtin", name: "launcher" }) : invoke("sys_start")).catch(() => {})}
      onContextMenu={(e) => (e.preventDefault(), invoke("sys_start").catch(() => {}))}
    >
      <svg viewBox="0 0 24 24" width={size * 0.5} height={size * 0.5} aria-hidden>
        <rect x="3" y="3" width="8.2" height="8.2" rx="1.6" fill="currentColor" />
        <rect x="12.8" y="3" width="8.2" height="8.2" rx="1.6" fill="currentColor" opacity=".85" />
        <rect x="3" y="12.8" width="8.2" height="8.2" rx="1.6" fill="currentColor" opacity=".85" />
        <rect x="12.8" y="12.8" width="8.2" height="8.2" rx="1.6" fill="currentColor" opacity=".7" />
      </svg>
    </button>
  );
}

interface SysStatus {
  lang: string;
  volume: number;
  muted: boolean;
  connected: boolean;
  internet: boolean;
}

function SystemZone({ size, seconds, pop, setPop, popRef }: { size: number; seconds: boolean; pop: null | "volume" | "calendar"; setPop: (p: null | "volume" | "calendar") => void; popRef: React.RefObject<HTMLDivElement | null> }) {
  const [st, setSt] = useState<SysStatus | null>(null);
  const now = useNow(seconds ? 1000 : 10_000);
  useEffect(() => {
    if (!inTauri) return;
    const load = () => invoke<SysStatus>("sys_status").then(setSt).catch(() => {});
    load();
    const t = setInterval(load, 1500);
    return () => clearInterval(t);
  }, []);
  const vol = st?.volume ?? 0;
  const volIcon = st?.muted || vol === 0 ? "VolumeX" : vol < 0.34 ? "Volume" : vol < 0.67 ? "Volume1" : "Volume2";
  const h = Math.max(36, size * 0.8);
  const time = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", ...(seconds ? { second: "2-digit" } : {}) });
  const date = now.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit", year: "numeric" });
  return (
    <div className="dock-sys" style={{ height: h }}>
      <button className="sys-btn" title="Значки в трее Windows" onClick={() => invoke("sys_tray").catch(() => {})}>
        <L name="ChevronUp" size={16} />
      </button>
      <button className="sys-btn lang" title="Сменить язык ввода" onClick={() => invoke("sys_lang_next").then(() => setTimeout(() => invoke<SysStatus>("sys_status").then(setSt), 250)).catch(() => {})} onContextMenu={(e) => (e.preventDefault(), invoke("sys_open", { kind: "language" }))}>
        {st?.lang ?? "…"}
      </button>
      <button className="sys-btn" title={st ? (st.internet ? "Интернет есть" : st.connected ? "Сеть без интернета" : "Нет сети") : "Сеть"} onClick={() => invoke("sys_open", { kind: "network" })} onContextMenu={(e) => (e.preventDefault(), invoke("sys_open", { kind: "network_settings" }))}>
        <L name={st && !st.connected ? "WifiOff" : "Wifi"} size={16} />
        {st && st.connected && !st.internet && <span className="sys-warn">!</span>}
      </button>
      <button className="sys-btn" title={`Громкость ${Math.round(vol * 100)}%`} onClick={() => setPop(pop === "volume" ? null : "volume")} onContextMenu={(e) => (e.preventDefault(), invoke("sys_toggle_mute"))}>
        <L name={volIcon} size={16} />
      </button>
      <button className="sys-clock" onClick={() => setPop(pop === "calendar" ? null : "calendar")} title={now.toLocaleDateString("ru-RU", { weekday: "long", day: "numeric", month: "long", year: "numeric" })}>
        <span>{time}</span>
        <span className="dim">{date}</span>
      </button>
      <AnimatePresence>
        {pop === "volume" && (
          <motion.div ref={popRef} className="dock-pop glass" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 8 }}>
            <div className="row" style={{ gap: 10 }}>
              <button className="sys-btn" onClick={() => invoke("sys_toggle_mute")}>
                <L name={volIcon} size={18} />
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round(vol * 100)}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  setSt((s) => (s ? { ...s, volume: v, muted: false } : s));
                  invoke("sys_set_volume", { level: v });
                }}
                style={{ flex: 1 }}
              />
              <span className="num" style={{ width: 34, textAlign: "right" }}>{Math.round(vol * 100)}</span>
            </div>
            <div className="row" style={{ gap: 6, marginTop: 10 }}>
              <button className="btn small" onClick={() => invoke("sys_open", { kind: "mixer" })}>Микшер</button>
              <button className="btn small" onClick={() => invoke("sys_open", { kind: "sound" })}>Звук Windows</button>
            </div>
          </motion.div>
        )}
        {pop === "calendar" && (
          <motion.div ref={popRef} className="dock-pop glass cal" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 8 }}>
            <MiniCalendar />
            <button className="btn small" style={{ marginTop: 8 }} onClick={() => invoke("sys_open", { kind: "datetime" })}>Дата и время Windows</button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function MiniCalendar() {
  const today = new Date();
  const [m, setM] = useState(new Date(today.getFullYear(), today.getMonth(), 1));
  const first = (m.getDay() + 6) % 7;
  const days = new Date(m.getFullYear(), m.getMonth() + 1, 0).getDate();
  const cells: (number | null)[] = [...Array(first).fill(null), ...Array.from({ length: days }, (_, i) => i + 1)];
  const isToday = (d: number) => d === today.getDate() && m.getMonth() === today.getMonth() && m.getFullYear() === today.getFullYear();
  return (
    <div className="mini-cal">
      <div className="row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
        <button className="sys-btn" onClick={() => setM(new Date(m.getFullYear(), m.getMonth() - 1, 1))}><L name="ChevronLeft" size={16} /></button>
        <b style={{ textTransform: "capitalize" }}>{m.toLocaleDateString("ru-RU", { month: "long", year: "numeric" })}</b>
        <button className="sys-btn" onClick={() => setM(new Date(m.getFullYear(), m.getMonth() + 1, 1))}><L name="ChevronRight" size={16} /></button>
      </div>
      <div className="mc-grid">
        {["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].map((d) => <span key={d} className="dim mc-h">{d}</span>)}
        {cells.map((d, i) => <span key={i} className={"mc-d" + (d && isToday(d) ? " today" : "")}>{d ?? ""}</span>)}
      </div>
    </div>
  );
}

const thumbCache = new Map<number, string>();

const DockPreview = forwardRef<HTMLDivElement, { item: DockItem; x: number; onEnter: () => void; onLeave: () => void; onDone: () => void }>(function DockPreview({ item, x, onEnter, onLeave, onDone }, ref) {
  const [thumbs, setThumbs] = useState<Record<number, string | null>>(() => Object.fromEntries(item.windows.map((w) => [w.hwnd, thumbCache.get(w.hwnd) ?? null])));
  const icon = useAppIcon(item.path, item.windows[0]?.hwnd, item.aumid ?? item.windows[0]?.aumid);
  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    const load = () =>
      item.windows.forEach((w) =>
        invoke<string | null>("window_thumb", { hwnd: w.hwnd, maxW: 260 }).then((t) => {
          if (t) thumbCache.set(w.hwnd, t);
          if (alive) setThumbs((m) => ({ ...m, [w.hwnd]: t }));
        }),
      );
    load();
    const t = setInterval(load, 2000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [item.windows.map((w) => w.hwnd).join(",")]);
  const cardW = 220;
  const total = Math.min(item.windows.length, 5) * (cardW + 10) + 14;
  const left = Math.max(8, Math.min(x - total / 2, window.innerWidth - total - 8));
  return (
    <motion.div ref={ref} className="dock-preview glass" style={{ left }} initial={{ opacity: 0, y: 10, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 8, scale: 0.97 }} transition={{ type: "spring", stiffness: 480, damping: 34 }} onMouseEnter={onEnter} onMouseLeave={onLeave}>
      {item.windows.slice(0, 5).map((w) => (
        <div key={w.hwnd} className={"dpv-card" + (w.active ? " active" : "")} style={{ width: cardW }} onClick={() => (invoke("window_activate", { hwnd: w.hwnd }), onDone())}>
          <div className="dpv-head">
            {icon ? <img src={icon} alt="" /> : <L name="AppWindow" size={13} />}
            <span className="ellipsis grow">{w.title || item.label}</span>
            <button className="dpv-x" title="Закрыть окно" onClick={(e) => (e.stopPropagation(), invoke("window_close", { hwnd: w.hwnd }))}>
              <L name="X" size={12} />
            </button>
          </div>
          <div className="dpv-img">
            {thumbs[w.hwnd] ? <img src={thumbs[w.hwnd]!} alt="" draggable={false} /> : <div className="dpv-ph">{w.minimized ? "Свёрнуто" : icon ? <img src={icon} alt="" style={{ width: 40, height: 40 }} /> : <L name="AppWindow" size={28} />}</div>}
          </div>
        </div>
      ))}
      {item.windows.length > 5 && <div className="dim" style={{ alignSelf: "center", fontSize: 12, padding: "0 6px" }}>ещё {item.windows.length - 5}</div>}
    </motion.div>
  );
});
