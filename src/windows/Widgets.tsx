import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useMemo, useRef, useState } from "react";
import { L } from "../components/Icon";
import { useHitRects } from "../lib/hit";
import { api, inTauri, on } from "../lib/ipc";
import { srv } from "../lib/servers";
import { startStore, useApp } from "../lib/store";
import type { GridBlock, Stats } from "../lib/types";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Visualizer } from "../components/Visualizer";
import { LoadBars } from "./island/blocks";
import { renderTemplate, WORLD_ZONES } from "../lib/template";
import { clock, fmtTime, useFrame, useNow } from "../lib/util";
import { weatherInfo } from "../lib/weather";
import { chime, timerLeft, useTimer } from "./island/timer";
import "./widgets.css";
import { ModHost } from "../components/ModHost";

const CELL = 120;
const GAP = 12;
const MARGIN = 28;


const KINDS: Record<string, { name: string; icon: string; size: [number, number] }> = {
  clock: { name: "Часы", icon: "Clock", size: [2, 1] },
  weather: { name: "Погода", icon: "CloudSun", size: [2, 2] },
  timer: { name: "Таймер", icon: "Timer", size: [1, 1] },
  cpu: { name: "ЦП и память", icon: "Cpu", size: [1, 1] },
  net: { name: "Сеть", icon: "Wifi", size: [1, 1] },
  servers: { name: "Серверы", icon: "Server", size: [2, 1] },
  note: { name: "Заметка", icon: "StickyNote", size: [2, 2] },
  music: { name: "Музыка", icon: "Music", size: [2, 1] },
  pixel: { name: "Точечный значок", icon: "Grid3x3", size: [1, 1] },
  load: { name: "ЦП, ГП, ОЗУ", icon: "Gauge", size: [2, 1] },
  calendar: { name: "Календарь", icon: "CalendarDays", size: [2, 2] },
  countdown: { name: "Обратный отсчёт", icon: "Hourglass", size: [2, 1] },
  photo: { name: "Фото", icon: "Image", size: [2, 2] },
  disks: { name: "Диски", icon: "HardDrive", size: [2, 1] },
  visualizer: { name: "Визуализатор", icon: "AudioWaveform", size: [2, 1] },
  worldclock: { name: "Мировое время", icon: "Globe2", size: [2, 1] },
  custom: { name: "Свой виджет", icon: "WandSparkles", size: [2, 1] },
};

export default function Widgets() {
  const cfg = useApp((s) => s.config?.widgets);
  const [stats, setStats] = useState<Stats | null>(null);
  const refs = useRef<Record<string, HTMLDivElement | null>>({});
  const [drag, setDrag] = useState<{ id: string; dx: number; dy: number; x0: number; y0: number } | null>(null);
  const edit = !!cfg?.edit;
  const items = cfg?.items ?? [];
  const fs = useApp((s) => s.fullscreen);

  useEffect(() => {
    startStore({ media: true, weather: true }).then(() => api.windowReady());
    const un = on<Stats>("sys://stats", setStats);
    return () => {
      un.then((f) => f());
    };
  }, []);

  const tileRefs = useMemo(() => items.map((b) => ({ get current() { return refs.current[b.id] ?? null; } })), [items]);
  useHitRects(tileRefs, 0, edit ? [[0, 0, window.innerWidth, window.innerHeight]] : []);

  const save = (next: GridBlock[]) => useApp.getState().patchSection("widgets", { items: next });
  const cols = Math.floor((window.innerWidth - MARGIN * 2 + GAP) / (CELL + GAP));
  const rows = Math.floor((window.innerHeight - MARGIN * 2 + GAP) / (CELL + GAP));
  const collide = (id: string, x: number, y: number, w: number, h: number) => items.some((b) => b.id !== id && x < b.x + b.w && x + w > b.x && y < b.y + b.h && y + h > b.y);

  const onUp = (e: React.PointerEvent) => {
    if (!drag) return;
    const b = items.find((x) => x.id === drag.id)!;
    const nx = Math.max(0, Math.min(cols - b.w, Math.round((drag.x0 + e.clientX - drag.dx - MARGIN) / (CELL + GAP))));
    const ny = Math.max(0, Math.min(rows - b.h, Math.round((drag.y0 + e.clientY - drag.dy - MARGIN) / (CELL + GAP))));
    setDrag(null);
    if (!collide(b.id, nx, ny, b.w, b.h)) save(items.map((x) => (x.id === b.id ? { ...x, x: nx, y: ny } : x)));
  };

  const add = (kind: string) => {
    const [w, h] = KINDS[kind].size;
    for (let y = 0; y <= rows - h; y++)
      for (let x = 0; x <= cols - w; x++)
        if (!collide("", x, y, w, h)) return save([...items, { id: kind + Date.now().toString(36), kind, x, y, w, h }]);
  };

  if (!cfg || fs.game) return null;
  return (
    <div className={"widgets-stage" + (edit ? " edit" : "") + (cfg.style === "dots" ? " dots" : "")} onPointerUp={onUp} onPointerMove={() => drag && setDrag({ ...drag })} style={{ ["--cell" as string]: CELL + "px" }}>
      <ModHost target="widgets" />
      {edit && <div className="wgrid" style={{ backgroundSize: `${CELL + GAP}px ${CELL + GAP}px`, backgroundPosition: `${MARGIN}px ${MARGIN}px` }} />}
      {items.map((b) => {
        const k = KINDS[b.kind];
        if (!k) return null;
        const left = MARGIN + b.x * (CELL + GAP);
        const top = MARGIN + b.y * (CELL + GAP);
        const isDrag = drag?.id === b.id;
        return (
          <motion.div
            key={b.id}
            ref={(el) => {
              refs.current[b.id] = el;
            }}
            className={"widget glass" + (isDrag ? " dragging" : "")}
            initial={{ opacity: 0, scale: 0.92 }}
            animate={{ opacity: 1, scale: 1, left, top, width: b.w * CELL + (b.w - 1) * GAP, height: b.h * CELL + (b.h - 1) * GAP }}
            transition={{ type: "spring", stiffness: 380, damping: 32 }}
            style={isDrag ? { translateX: lastPointer.x - drag.dx, translateY: lastPointer.y - drag.dy, zIndex: 10 } : undefined}
            onPointerDown={(e) => {
              if (!edit || (e.target as HTMLElement).closest("button,textarea,input")) return;
              (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
              setDrag({ id: b.id, dx: e.clientX, dy: e.clientY, x0: left, y0: top });
            }}
          >
            <WidgetBody b={b} stats={stats} />
            {edit && (
              <div className="wtools">
                {([[1, 1], [2, 1], [2, 2], [3, 2], [4, 2]] as const).map(([w, h]) => (
                  <button
                    key={`${w}${h}`}
                    className={b.w === w && b.h === h ? "on" : ""}
                    onClick={() => !collide(b.id, b.x, b.y, w, h) && b.x + w <= cols && save(items.map((x) => (x.id === b.id ? { ...x, w, h } : x)))}
                  >
                    {w}×{h}
                  </button>
                ))}
                <button onClick={() => save(items.filter((x) => x.id !== b.id))} title="Убрать">
                  <L name="X" size={12} />
                </button>
              </div>
            )}
          </motion.div>
        );
      })}
      <AnimatePresence>
        {edit && (
          <motion.div className="wpalette glass" initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 20 }}>
            <span className="dim" style={{ fontSize: 12.5 }}>Добавить:</span>
            {Object.entries(KINDS).map(([k, v]) => (
              <button key={k} className="chip" onClick={() => add(k)}>
                <L name={v.icon} size={14} /> {v.name}
              </button>
            ))}
            <button className="btn small primary" onClick={() => useApp.getState().patchSection("widgets", { edit: false })}>
              <L name="Check" size={14} /> Готово
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

const lastPointer = { x: 0, y: 0 };
window.addEventListener("pointermove", (e) => {
  lastPointer.x = e.clientX;
  lastPointer.y = e.clientY;
});

function WidgetBody({ b, stats }: { b: GridBlock; stats: Stats | null }) {
  switch (b.kind) {
    case "clock":
      return <ClockW big={b.h > 1} />;
    case "weather":
      return <WeatherW tall={b.h > 1} />;
    case "timer":
      return <TimerW />;
    case "cpu":
      return <CpuW stats={stats} />;
    case "net":
      return <NetW stats={stats} />;
    case "servers":
      return <ServersW />;
    case "note":
      return <NoteW />;
    case "music":
      return <MusicW />;
    case "pixel":
      return <PixelW b={b} />;
    case "load":
      return <LoadBars stats={stats} />;
    case "calendar":
      return <CalendarW />;
    case "countdown":
      return <CountdownW b={b} />;
    case "photo":
      return <PhotoW b={b} />;
    case "disks":
      return <DisksW stats={stats} />;
    case "visualizer":
      return <VisW />;
    case "worldclock":
      return <WorldClockW b={b} />;
    case "custom":
      return <CustomW b={b} stats={stats} />;
    default:
      return null;
  }
}

function ClockW({ big }: { big: boolean }) {
  const now = useNow(1000);
  return (
    <div className="w-pad col" style={{ justifyContent: "center", gap: 2, height: "100%" }}>
      <div className="num w-clock" style={{ fontSize: big ? 64 : 46 }}>{clock(now)}</div>
      <div className="dim">{now.toLocaleDateString("ru-RU", { weekday: "long", day: "numeric", month: "long" })}</div>
    </div>
  );
}

function WeatherW({ tall }: { tall: boolean }) {
  const w = useApp((s) => s.weather);
  if (!w) return <div className="w-pad dim">Город для погоды не выбран</div>;
  const info = weatherInfo(w.code, w.is_day);
  return (
    <div className="w-pad col" style={{ gap: 6, height: "100%" }}>
      <div className="row" style={{ gap: 10 }}>
        <L name={info.icon} size={tall ? 40 : 30} stroke={1.5} />
        <div>
          <div className="num" style={{ fontSize: tall ? 40 : 30, fontWeight: 650, lineHeight: 1 }}>{Math.round(w.temp)}°</div>
          <div className="dim" style={{ fontSize: 12 }}>{w.city}</div>
        </div>
      </div>
      {tall && (
        <>
          <div className="dim" style={{ fontSize: 12.5 }}>{info.label} · ветер {w.wind.toFixed(0)} м/с · {Math.round(w.humidity)}%</div>
          <div className="row" style={{ marginTop: "auto", justifyContent: "space-between" }}>
            {w.hourly.filter((_, i) => i % 3 === 0).slice(0, 5).map((h, i) => (
              <div key={i} className="col" style={{ alignItems: "center", gap: 3, fontSize: 12 }}>
                <span className="dim">{h.time}</span>
                <L name={weatherInfo(h.code).icon} size={16} />
                <span className="num">{Math.round(h.temp)}°</span>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

function TimerW() {
  const t = useTimer();
  useFrame(!!t.endAt, 4);
  const left = timerLeft(t);
  const active = !!t.endAt || t.left > 0;
  useEffect(() => {
    if (t.endAt && left <= 0) {
      t.reset();
      chime();
    }
  });
  const p = t.total ? 1 - left / t.total : 0;
  return (
    <div className="w-pad col" style={{ alignItems: "center", justifyContent: "center", height: "100%", gap: 6 }}>
      <Ring p={active ? p : 0} label={active ? fmtTime(left) : "25:00"} />
      <div className="row" style={{ gap: 4 }}>
        {!active ? (
          <button className="btn small" onClick={() => t.start(25 * 60_000, "Помодоро")}>Старт</button>
        ) : (
          <>
            <button className="btn small icon" onClick={() => (t.endAt ? t.pause() : t.resume())}><L name={t.endAt ? "Pause" : "Play"} size={13} /></button>
            <button className="btn small icon" onClick={t.reset}><L name="X" size={13} /></button>
          </>
        )}
      </div>
    </div>
  );
}

function Ring({ p, label, size = 64 }: { p: number; label: string; size?: number }) {
  const r = size / 2 - 5;
  const c = 2 * Math.PI * r;
  return (
    <div style={{ position: "relative", width: size, height: size }}>
      <svg width={size} height={size} style={{ transform: "rotate(-90deg)" }}>
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--line)" strokeWidth={5} />
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--accent)" strokeWidth={5} strokeLinecap="round" strokeDasharray={c} strokeDashoffset={c * (1 - Math.min(1, Math.max(0, p)))} style={{ transition: "stroke-dashoffset .5s" }} />
      </svg>
      <div className="num" style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center", fontSize: size > 60 ? 14 : 12, fontWeight: 600 }}>{label}</div>
    </div>
  );
}

function CpuW({ stats }: { stats: Stats | null }) {
  const mem = stats ? stats.mem_used / Math.max(1, stats.mem_total) : 0;
  return (
    <div className="w-pad row" style={{ justifyContent: "space-around", height: "100%" }}>
      <div className="col" style={{ alignItems: "center", gap: 4 }}>
        <Ring p={(stats?.cpu ?? 0) / 100} label={`${Math.round(stats?.cpu ?? 0)}%`} size={46} />
        <span className="dim" style={{ fontSize: 11 }}>ЦП</span>
      </div>
      <div className="col" style={{ alignItems: "center", gap: 4 }}>
        <Ring p={mem} label={`${Math.round(mem * 100)}%`} size={46} />
        <span className="dim" style={{ fontSize: 11 }}>Память</span>
      </div>
    </div>
  );
}

function rate(n: number) {
  if (n < 1024) return `${n} Б/с`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} КБ/с`;
  return `${(n / 1024 / 1024).toFixed(1)} МБ/с`;
}

function NetW({ stats }: { stats: Stats | null }) {
  return (
    <div className="w-pad col" style={{ justifyContent: "center", gap: 8, height: "100%", fontSize: 13 }}>
      <div className="row"><L name="Download" size={15} /> <span className="num">{rate(stats?.rx ?? 0)}</span></div>
      <div className="row"><L name="Upload" size={15} /> <span className="num">{rate(stats?.tx ?? 0)}</span></div>
    </div>
  );
}

function ServersW() {
  const servers = useApp((s) => s.config?.servers.list ?? []);
  const every = useApp((s) => s.config?.servers.monitor_interval_s ?? 60);
  const [st, setSt] = useState<Record<string, { online: boolean; latency_ms: number; disk: { free: string; percent: string } | null }>>({});
  useEffect(() => {
    if (!inTauri) return;
    const load = () => servers.forEach((s) => srv.status(s.id).then((r) => setSt((m) => ({ ...m, [s.id]: r }))).catch(() => setSt((m) => ({ ...m, [s.id]: { online: false, latency_ms: 0, disk: null } }))));
    load();
    const t = setInterval(load, Math.max(20, every) * 1000);
    return () => clearInterval(t);
  }, [servers, every]);
  if (servers.length === 0) return <div className="w-pad dim">Серверы не добавлены</div>;
  return (
    <div className="w-pad col" style={{ gap: 6, height: "100%", overflow: "hidden" }}>
      {servers.slice(0, 4).map((s) => {
        const x = st[s.id];
        return (
          <div key={s.id} className="row" style={{ gap: 8, fontSize: 13 }}>
            <span className={"st " + (!x ? "connecting" : x.online ? "open" : "error")} />
            <span className="grow ellipsis">{s.name}</span>
            <span className="dim num">{x?.online ? `${x.latency_ms} мс` : x ? "нет связи" : "…"}</span>
            {x?.disk && <span className="dim num">{x.disk.percent}</span>}
          </div>
        );
      })}
    </div>
  );
}

function NoteW() {
  const note = useApp((s) => s.config?.widgets.note ?? "");
  const [v, setV] = useState(note);
  useEffect(() => setV(note), [note]);
  return (
    <textarea
      className="w-note"
      value={v}
      placeholder="Заметка…"
      onChange={(e) => setV(e.target.value)}
      onBlur={() => v !== note && useApp.getState().patchSection("widgets", { note: v })}
    />
  );
}

function MusicW() {
  const m = useApp((s) => s.media);
  if (!m?.available) return <div className="w-pad dim row"><L name="Music" size={18} /> Тишина</div>;
  return (
    <div className="w-pad row" style={{ gap: 12, height: "100%" }}>
      <div className="w-cover">{m.cover ? <img src={m.cover} alt="" /> : <L name="Music2" size={22} />}</div>
      <div className="grow" style={{ minWidth: 0 }}>
        <div className="ellipsis" style={{ fontWeight: 600 }}>{m.title}</div>
        <div className="ellipsis dim" style={{ fontSize: 12.5 }}>{m.artist}</div>
        <div className="row" style={{ gap: 2, marginTop: 4 }}>
          <button className="round-btn" style={{ width: 30, height: 30 }} onClick={() => api.mediaControl("prev")}><L name="SkipBack" size={15} /></button>
          <button className="round-btn" style={{ width: 30, height: 30 }} onClick={() => api.mediaControl("toggle")}><L name={m.playing ? "Pause" : "Play"} size={15} /></button>
          <button className="round-btn" style={{ width: 30, height: 30 }} onClick={() => api.mediaControl("next")}><L name="SkipForward" size={15} /></button>
        </div>
      </div>
    </div>
  );
}

const GLYPHS: Record<string, string[][]> = {
  eye: [
    ["000000000", "001111100", "011000110", "110111011", "101111101", "110111011", "011000110", "001111100", "000000000"],
    ["000000000", "000000000", "000000000", "011111110", "111111111", "011111110", "000000000", "000000000", "000000000"],
  ],
  heart: [
    ["000000000", "011000110", "111101111", "111111111", "111111111", "011111110", "001111100", "000111000", "000010000"],
    ["000000000", "000000000", "001101100", "011111110", "011111110", "001111100", "000111000", "000010000", "000000000"],
  ],
  smile: [
    ["001111100", "010000010", "101000101", "100000001", "100000001", "101000101", "100111001", "010000010", "001111100"],
    ["001111100", "010000010", "100000001", "101101101", "100000001", "101000101", "100111001", "010000010", "001111100"],
  ],
  planet: [
    ["000000000", "000111000", "001111100", "111111111", "001111100", "000111000", "000000000", "000000000", "000000000"],
    ["000000000", "000111000", "101111101", "011111110", "101111101", "000111000", "000000000", "000000000", "000000000"],
  ],
};

function PixelW({ b }: { b: GridBlock }) {
  const kinds = Object.keys(GLYPHS);
  const glyph = (b.glyph as string) || "heart";
  const [frame, setFrame] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setFrame((f) => (f + 1) % 2), glyph === "eye" ? 2600 : 700);
    return () => clearInterval(t);
  }, [glyph]);
  const g = GLYPHS[glyph][glyph === "eye" ? (frame === 1 ? 1 : 0) : frame];
  const next = () => {
    const items = useApp.getState().config!.widgets.items;
    const n = kinds[(kinds.indexOf(glyph) + 1) % kinds.length];
    useApp.getState().patchSection("widgets", { items: items.map((x) => (x.id === b.id ? { ...x, glyph: n } : x)) });
  };
  return (
    <button className="pixel" onClick={next} title="Нажми, чтобы сменить значок">
      {g.map((row, y) => row.split("").map((c, x) => <i key={`${x}-${y}`} className={c === "1" ? "on" : ""} />))}
    </button>
  );
}

function CalendarW() {
  const now = useNow();
  const y = now.getFullYear();
  const m = now.getMonth();
  const first = (new Date(y, m, 1).getDay() + 6) % 7;
  const days = new Date(y, m + 1, 0).getDate();
  const cells: (number | null)[] = [...Array(first).fill(null), ...Array.from({ length: days }, (_, i) => i + 1)];
  return (
    <div className="w-pad col" style={{ height: "100%", gap: 4 }}>
      <div style={{ fontWeight: 650, textTransform: "capitalize" }}>{now.toLocaleDateString("ru-RU", { month: "long", year: "numeric" })}</div>
      <div className="w-cal">
        {["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].map((d) => <span key={d} className="dim">{d}</span>)}
        {cells.map((d, i) => <span key={i} className={d === now.getDate() ? "today" : ""}>{d ?? ""}</span>)}
      </div>
    </div>
  );
}

function CountdownW({ b }: { b: GridBlock }) {
  const now = useNow(1000);
  const nextNY = new Date(now.getFullYear() + 1, 0, 1);
  const target = (b.date as string) ? new Date(b.date as string) : nextNY;
  const title = (b.title as string) || (b.date ? "До события" : "До Нового года");
  const ms = target.getTime() - now.getTime();
  const d = Math.floor(ms / 86_400_000);
  const h = Math.floor((ms % 86_400_000) / 3_600_000);
  const mi = Math.floor((ms % 3_600_000) / 60_000);
  const s = Math.floor((ms % 60_000) / 1000);
  return (
    <div className="w-pad col" style={{ justifyContent: "center", height: "100%", gap: 4 }}>
      <div className="dim ellipsis" style={{ fontSize: 12.5 }}>{title}</div>
      {ms <= 0 ? (
        <div style={{ fontSize: 26, fontWeight: 700 }}>Наступило!</div>
      ) : (
        <div className="row num" style={{ gap: 10, alignItems: "baseline" }}>
          <span><b style={{ fontSize: 30 }}>{d}</b> <span className="dim">дн</span></span>
          <span><b style={{ fontSize: 22 }}>{String(h).padStart(2, "0")}:{String(mi).padStart(2, "0")}</b><span className="dim" style={{ fontSize: 13 }}>:{String(s).padStart(2, "0")}</span></span>
        </div>
      )}
    </div>
  );
}

function PhotoW({ b }: { b: GridBlock }) {
  const path = (b.path as string) || "";
  if (!path) return <div className="w-pad dim col" style={{ justifyContent: "center", height: "100%", alignItems: "center", gap: 6 }}><L name="Image" size={22} />Выбери фото в настройках виджетов</div>;
  const src = inTauri ? convertFileSrc(path) : path;
  return <img src={src} alt="" style={{ width: "100%", height: "100%", objectFit: "cover", borderRadius: "inherit", display: "block" }} />;
}

function gb(n: number) {
  return n >= 1e12 ? `${(n / 1e12).toFixed(1)} ТБ` : `${Math.round(n / 1e9)} ГБ`;
}

function DisksW({ stats }: { stats: Stats | null }) {
  const disks = stats?.disks ?? [];
  if (disks.length === 0) return <div className="w-pad dim">Диски появятся через пару секунд</div>;
  return (
    <div className="w-pad col" style={{ gap: 7, height: "100%", justifyContent: "center", overflow: "hidden" }}>
      {disks.slice(0, 4).map((d) => {
        const used = 1 - d.free / Math.max(1, d.total);
        return (
          <div key={d.name} className="cc-meter">
            <div className="row" style={{ justifyContent: "space-between", fontSize: 11.5 }}>
              <span className="mono">{d.name}</span>
              <span className="dim num">свободно {gb(d.free)} из {gb(d.total)}</span>
            </div>
            <div className="cc-bar"><i style={{ width: `${used * 100}%`, background: used > 0.9 ? "var(--err)" : undefined }} /></div>
          </div>
        );
      })}
    </div>
  );
}

function VisW() {
  const media = useApp((s) => s.media);
  const style = useApp((s) => s.config?.music.visualizer_style ?? "bars");
  return (
    <div style={{ position: "absolute", inset: 0, borderRadius: "inherit", overflow: "hidden" }}>
      <Visualizer who="widgets" style={style} bars={32} active={!!media?.playing} />
      {!media?.playing && <div className="w-pad dim row" style={{ position: "absolute", inset: 0 }}><L name="AudioWaveform" size={18} /> Музыка не играет</div>}
    </div>
  );
}

const ZONES = WORLD_ZONES;

function WorldClockW({ b }: { b: GridBlock }) {
  const now = useNow(1000 * 30);
  const zones = ((b.zones as string[]) ?? ["Europe/Moscow", "Europe/London", "America/New_York"]).slice(0, b.w > 2 ? 4 : 3);
  return (
    <div className="w-pad row" style={{ justifyContent: "space-around", height: "100%" }}>
      {zones.map((tz) => {
        let t = "—";
        try {
          t = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", timeZone: tz });
        } catch {
          /* bad zone */
        }
        return (
          <div key={tz} className="col" style={{ alignItems: "center", gap: 2 }}>
            <span className="num" style={{ fontSize: 22, fontWeight: 650 }}>{t}</span>
            <span className="dim" style={{ fontSize: 11 }}>{ZONES.find((z) => z.tz === tz)?.label ?? tz.split("/").pop()?.replace("_", " ")}</span>
          </div>
        );
      })}
    </div>
  );
}

function CustomW({ b, stats }: { b: GridBlock; stats: Stats | null }) {
  const now = useNow(1000);
  const media = useApp((s) => s.media);
  const weather = useApp((s) => s.weather);
  const text = renderTemplate((b.template as string) || "{time}\n{weekday}, {date}", { now, media, weather, stats });
  const size = (b.size as number) || 22;
  const align = (b.align as "left" | "center" | "right") || "left";
  return (
    <div className="w-pad" style={{ height: "100%", display: "flex", flexDirection: "column", justifyContent: "center", textAlign: align, whiteSpace: "pre-wrap", fontSize: size, fontWeight: (b.bold as boolean) ? 700 : 500, lineHeight: 1.25, color: (b.color as string) || undefined, overflow: "hidden" }}>
      {text}
    </div>
  );
}
