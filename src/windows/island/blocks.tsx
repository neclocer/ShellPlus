import { motion } from "framer-motion";
import { useEffect, useState, type ReactNode } from "react";
import { Icon, L } from "../../components/Icon";
import { api } from "../../lib/ipc";
import { useLivePosition } from "../../lib/media";
import { useApp } from "../../lib/store";
import type { Action, GridBlock, MediaState } from "../../lib/types";
import { clock, fmtTime, useFrame, useNow } from "../../lib/util";
import { weatherInfo } from "../../lib/weather";
import { timerLeft, useTimer } from "./timer";
import { Visualizer } from "../../components/Visualizer";
import { profilesApi, useProfiles } from "../../lib/profiles";
import { ControlBlock } from "./ControlTab";
import { useStats } from "../../lib/stats";
import type { Stats } from "../../lib/types";

export function run(action: Action) {
  api.runAction(action).catch((e) => api.log("warn", String(e)));
}
const builtin = (name: string, arg?: string) => run({ type: "builtin", name, arg });

export function Cover({ media, size, radius = 12 }: { media: MediaState | null; size: number; radius?: number }) {
  return (
    <div className="cover" style={{ width: size, height: size, borderRadius: radius }}>
      {media?.cover ? <img src={media.cover} alt="" draggable={false} /> : <L name="Music2" size={size * 0.38} />}
    </div>
  );
}

export function Progress({ media, seekable = true }: { media: MediaState; seekable?: boolean }) {
  const pos = useLivePosition(media, 8);
  const dur = media.duration_ms;
  const p = dur > 0 ? (pos / dur) * 100 : 0;
  return (
    <div className="progress-wrap">
      <div
        className={"progress" + (seekable && dur > 0 ? " seekable" : "")}
        onClick={(e) => {
          if (!seekable || dur <= 0) return;
          const b = e.currentTarget.getBoundingClientRect();
          api.mediaControl("seek", Math.round(((e.clientX - b.left) / b.width) * dur));
        }}
      >
        <div className="bar" style={{ width: `${p}%` }} />
      </div>
      <div className="row num dim" style={{ fontSize: 11, justifyContent: "space-between" }}>
        <span>{fmtTime(pos)}</span>
        <span>{dur > 0 ? fmtTime(dur) : ""}</span>
      </div>
    </div>
  );
}

export function Controls({ media, big }: { media: MediaState; big?: boolean }) {
  return (
    <div className="row" style={{ justifyContent: "center", gap: big ? 14 : 6 }}>
      <button className="round-btn" onClick={() => api.mediaControl("prev")} title="Назад">
        <L name="SkipBack" size={big ? 22 : 18} />
      </button>
      <button className={"round-btn" + (big ? " big" : "")} onClick={() => api.mediaControl("toggle")} title="Пауза / играть">
        <L name={media.playing ? "Pause" : "Play"} size={big ? 24 : 20} />
      </button>
      <button className="round-btn" onClick={() => api.mediaControl("next")} title="Вперёд">
        <L name="SkipForward" size={big ? 22 : 18} />
      </button>
    </div>
  );
}

function PlayerBlock() {
  const media = useApp((s) => s.media);
  if (!media?.available) {
    return (
      <div className="block-empty">
        <L name="Music" size={26} />
        <div>Ничего не играет</div>
        <div className="dim" style={{ fontSize: 12 }}>Включи музыку в любом плеере — трек появится здесь</div>
      </div>
    );
  }
  return (
    <div className="player-block">
      {media.cover && <img className="player-bg" src={media.cover} alt="" />}
      <div className="row" style={{ gap: 14, position: "relative" }}>
        <Cover media={media} size={86} />
        <div className="grow">
          <div className="track-title">{media.title}</div>
          <div className="dim ellipsis">{media.artist}</div>
          <div style={{ marginTop: 8 }}>
            <Controls media={media} />
          </div>
        </div>
      </div>
      <div style={{ position: "relative", marginTop: "auto" }}>
        <Progress media={media} />
      </div>
    </div>
  );
}

function TimerBlock() {
  const t = useTimer();
  useFrame(!!t.endAt, 4);
  const left = timerLeft(t);
  const active = t.endAt !== null || t.left > 0;
  return (
    <div className="timer-block">
      <div className="row" style={{ justifyContent: "space-between" }}>
        <span className="dim" style={{ fontSize: 12 }}>Таймер</span>
        {active && (
          <button className="btn small ghost icon" onClick={t.reset} title="Сбросить">
            <L name="X" size={14} />
          </button>
        )}
      </div>
      <div className="timer-digits num">{active ? fmtTime(left) : "25:00"}</div>
      <div className="row" style={{ gap: 6 }}>
        {!active && (
          <>
            <button className="btn small" onClick={() => t.start(5 * 60_000)}>5</button>
            <button className="btn small" onClick={() => t.start(15 * 60_000)}>15</button>
            <button className="btn small primary" onClick={() => t.start(25 * 60_000, "Помодоро")}>25</button>
          </>
        )}
        {active && (
          <>
            <button className="btn small" onClick={() => (t.endAt ? t.pause() : t.resume())}>
              <L name={t.endAt ? "Pause" : "Play"} size={14} />
            </button>
            <button className="btn small" onClick={() => t.add(60_000)}>+1</button>
            <button className="btn small" onClick={() => t.add(5 * 60_000)}>+5</button>
          </>
        )}
      </div>
    </div>
  );
}

function ConfirmButton({ icon, title, onConfirm }: { icon: string; title: string; onConfirm: () => void }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 3000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <button
      className={"sys-btn" + (armed ? " armed" : "")}
      title={armed ? `Нажми ещё раз: ${title.toLowerCase()}` : title}
      onClick={() => (armed ? (setArmed(false), onConfirm()) : setArmed(true))}
    >
      <L name={icon} size={18} />
      {armed && <span className="sys-armed-label">ещё раз</span>}
    </button>
  );
}

function SystemBlock() {
  return (
    <div className="system-block">
      <button className="sys-btn" title="Заблокировать" onClick={() => builtin("lock")}>
        <L name="Lock" size={18} />
      </button>
      <button className="sys-btn" title="Сон" onClick={() => builtin("sleep")}>
        <L name="Moon" size={18} />
      </button>
      <ConfirmButton icon="RotateCcw" title="Перезагрузка" onConfirm={() => builtin("restart")} />
      <ConfirmButton icon="Power" title="Выключение" onConfirm={() => builtin("shutdown")} />
      <button className="sys-btn" title="Тише" onClick={() => builtin("volume_down")}>
        <L name="Volume1" size={18} />
      </button>
      <button className="sys-btn" title="Громче" onClick={() => builtin("volume_up")}>
        <L name="Volume2" size={18} />
      </button>
      <button className="sys-btn" title="Темнее" onClick={() => builtin("brightness_down")}>
        <L name="SunDim" size={18} />
      </button>
      <button className="sys-btn" title="Ярче" onClick={() => builtin("brightness_up")}>
        <L name="SunMedium" size={18} />
      </button>
    </div>
  );
}

function ScreenshotBlock() {
  return (
    <div className="row" style={{ height: "100%", gap: 8, padding: 10 }}>
      <button className="big-action" onClick={() => builtin("screenshot")}>
        <L name="Scissors" size={20} />
        <span>Область</span>
      </button>
      <button className="big-action" onClick={() => builtin("screenshot_full")}>
        <L name="Monitor" size={20} />
        <span>Экран</span>
      </button>
    </div>
  );
}

function AppsBlock() {
  const apps = useApp((s) => s.config?.island.pinned_apps ?? []);
  return (
    <div className="apps-block">
      {apps.map((a, i) => (
        <motion.button
          key={i}
          className="app-btn"
          title={a.label}
          whileHover={{ y: -3, scale: 1.06 }}
          whileTap={{ scale: 0.94 }}
          onClick={() => run({ type: "launch", path: a.path, args: a.args ?? "" })}
        >
          {a.icon ? <Icon icon={a.icon} size={26} /> : <span className="app-letter">{a.label.slice(0, 1).toUpperCase()}</span>}
        </motion.button>
      ))}
      <button className="app-btn add" title="Закрепить программу" onClick={() => api.openWindow("settings", "island")}>
        <L name="Plus" size={18} />
      </button>
    </div>
  );
}

function WeatherBlock() {
  const w = useApp((s) => s.weather);
  if (!w) {
    return (
      <div className="block-empty">
        <L name="CloudSun" size={24} />
        <button className="btn small" onClick={() => api.openWindow("settings", "weather")}>Указать город</button>
      </div>
    );
  }
  const info = weatherInfo(w.code, w.is_day);
  return (
    <div className="row" style={{ padding: 14, gap: 12, height: "100%" }}>
      <L name={info.icon} size={34} />
      <div>
        <div className="num" style={{ fontSize: 26, fontWeight: 600 }}>{Math.round(w.temp)}°</div>
        <div className="dim" style={{ fontSize: 12 }}>{info.label}, {w.city}</div>
      </div>
    </div>
  );
}

function ClockBlock() {
  const now = useNow();
  return (
    <div className="col" style={{ padding: 14, gap: 2, justifyContent: "center", height: "100%" }}>
      <div className="num" style={{ fontSize: 38, fontWeight: 650, letterSpacing: "-0.02em" }}>{clock(now)}</div>
      <div className="dim">{now.toLocaleDateString("ru-RU", { weekday: "long", day: "numeric", month: "long" })}</div>
    </div>
  );
}

function VisualizerBlock() {
  const media = useApp((s) => s.media);
  const style = useApp((s) => s.config?.music.visualizer_style ?? "bars");
  return (
    <div className="vis-block">
      <Visualizer who="island" style={style} bars={32} active={!!media?.playing} cover={media?.cover} />
      {!media?.playing && <div className="block-empty" style={{ position: "absolute", inset: 0 }}><L name="AudioWaveform" size={22} /><span className="dim" style={{ fontSize: 12 }}>Включи музыку</span></div>}
    </div>
  );
}

function ProfilesBlock() {
  const { list, active, setActive } = useProfiles();
  if (list.length === 0)
    return (
      <div className="block-empty">
        <L name="Layers" size={22} />
        <button className="btn small" onClick={() => api.openWindow("settings", "profiles")}>Создать профиль</button>
      </div>
    );
  return (
    <div className="profiles-block">
      {list.map((p) => (
        <motion.button key={p.id} className={"profile-chip" + (p.id === active ? " on" : "")} whileTap={{ scale: 0.94 }} onClick={() => (setActive(p.id), profilesApi.apply(p.id).catch((e) => api.log("warn", String(e))))} style={p.color ? { ["--pc" as string]: p.color } : undefined}>
          <span style={{ color: p.color || undefined }}><L name={p.icon || "Layers"} size={20} /></span>
          <span className="ellipsis" style={{ maxWidth: 70 }}>{p.name}</span>
        </motion.button>
      ))}
    </div>
  );
}

export function LoadBars({ stats }: { stats: Stats | null }) {
  const rows: [string, number | null][] = [
    ["ЦП", stats ? stats.cpu / 100 : 0],
    ["ГП", stats?.gpu == null ? null : stats.gpu / 100],
    ["ОЗУ", stats ? stats.mem_used / Math.max(1, stats.mem_total) : 0],
  ];
  return (
    <div className="load-block">
      {rows.map(([k, v]) => (
        <div key={k} className="cc-meter">
          <div className="row" style={{ justifyContent: "space-between", fontSize: 11.5 }}>
            <span className="dim">{k}</span>
            <span className="num">{v === null ? "нет данных" : Math.round(v * 100) + "%"}</span>
          </div>
          <div className="cc-bar"><i style={{ width: `${(v ?? 0) * 100}%`, background: (v ?? 0) > 0.85 ? "var(--err)" : undefined }} /></div>
        </div>
      ))}
    </div>
  );
}

function LoadBlock() {
  return <LoadBars stats={useStats()} />;
}

export const BLOCKS: Record<string, { name: string; icon: string; render: () => ReactNode; min: [number, number] }> = {
  player: { name: "Плеер", icon: "Music", render: () => <PlayerBlock />, min: [3, 2] },
  timer: { name: "Таймер", icon: "Timer", render: () => <TimerBlock />, min: [2, 1] },
  system: { name: "Кнопки системы", icon: "Power", render: () => <SystemBlock />, min: [2, 1] },
  screenshot: { name: "Скриншот", icon: "Camera", render: () => <ScreenshotBlock />, min: [2, 1] },
  apps: { name: "Закреплённые программы", icon: "LayoutGrid", render: () => <AppsBlock />, min: [2, 1] },
  weather: { name: "Погода", icon: "CloudSun", render: () => <WeatherBlock />, min: [2, 1] },
  clock: { name: "Часы", icon: "Clock", render: () => <ClockBlock />, min: [2, 1] },
  visualizer: { name: "Визуализатор музыки", icon: "AudioWaveform", render: () => <VisualizerBlock />, min: [2, 1] },
  profiles: { name: "Профили", icon: "Layers", render: () => <ProfilesBlock />, min: [2, 1] },
  load: { name: "Нагрузка ЦП, ГП, ОЗУ", icon: "Gauge", render: () => <LoadBlock />, min: [2, 1] },
  control: { name: "Быстрые переключатели", icon: "Wifi", render: () => <ControlBlock />, min: [2, 1] },
};

export function HomeGrid({ blocks }: { blocks: GridBlock[] }) {
  return (
    <div className="home-grid">
      {blocks.map((b, i) => {
        const def = BLOCKS[b.kind];
        if (!def) return null;
        return (
          <motion.div
            key={b.id}
            className="tile home-block"
            style={{ gridColumn: `${b.x + 1} / span ${b.w}`, gridRow: `${b.y + 1} / span ${b.h}` }}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 0.05 + i * 0.025, type: "spring", stiffness: 420, damping: 32 }}
          >
            {def.render()}
          </motion.div>
        );
      })}
    </div>
  );
}
