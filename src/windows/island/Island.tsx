import { AnimatePresence, motion } from "framer-motion";
import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { L } from "../../components/Icon";
import { useHitRects } from "../../lib/hit";
import { api, inTauri, invoke, on } from "../../lib/ipc";
import { useCoverAccent } from "../../lib/media";
import { startStore, useApp } from "../../lib/store";
import type { IslandNotify, MediaState } from "../../lib/types";
import { clock, fmtTime, useFrame, useNow } from "../../lib/util";
import { weatherInfo } from "../../lib/weather";
import { HomeGrid } from "./blocks";
import "./island.css";
import { MusicTab, WeatherTab } from "./tabs";
import { chime, timerLeft, useTimer } from "./timer";
import { ModHost } from "../../components/ModHost";
import { Visualizer } from "../../components/Visualizer";
import { Decor, seasonFor } from "./Decor";

const ClipboardTab = lazy(() => import("./ClipboardTab"));
const ServersTab = lazy(() => import("./ServersTab"));
const ControlTab = lazy(() => import("./ControlTab").then((m) => ({ default: m.ControlTab })));
const NotificationsTab = lazy(() => import("./NotificationsTab").then((m) => ({ default: m.NotificationsTab })));
const TelegramTab = lazy(() => import("./TelegramTab").then((m) => ({ default: m.TelegramTab })));

const TAB_NAMES: Record<string, { label: string; icon: string }> = {
  home: { label: "Главная", icon: "House" },
  control: { label: "Пункт", icon: "Gauge" },
  notifications: { label: "Уведомления", icon: "Bell" },
  music: { label: "Музыка", icon: "Music" },
  weather: { label: "Погода", icon: "CloudSun" },
  clipboard: { label: "Буфер", icon: "Clipboard" },
  telegram: { label: "Telegram", icon: "Send" },
  servers: { label: "Серверы", icon: "Server" },
};

const SPRING = { type: "spring" as const, stiffness: 400, damping: 32 };
const CARD_SPRING = { type: "spring" as const, stiffness: 520, damping: 22 };

interface Card extends IslandNotify {
  id: number;
  cover?: string | null;
  level?: number;
}

export default function Island() {
  const config = useApp((s) => s.config);
  const media = useApp((s) => s.media);
  const weather = useApp((s) => s.weather);
  const [expanded, setExpanded] = useState(false);
  const [hover, setHover] = useState(false);
  const [tab, setTab] = useState("home");
  const [card, setCard] = useState<Card | null>(null);
  const queue = useRef<Card[]>([]);
  const cardId = useRef(1);
  const islandRef = useRef<HTMLDivElement>(null);
  const timers = useRef<{ open?: number; close?: number }>({});
  const timer = useTimer();
  useCoverAccent();

  useEffect(() => {
    startStore({ media: true, weather: true }).then(() => api.windowReady());
  }, []);

  const cardRef = useRef<Card | null>(null);
  const showNext = () => {
    const next = queue.current.shift() ?? null;
    cardRef.current = next;
    setCard(next);
  };
  const unread = useRef(0);
  const [badge, setBadge] = useState(0);
  const pushCard = (c: Omit<Card, "id">) => {
    if (inTauri && c.kind !== "track") invoke("notif_add", { kind: c.kind, title: c.title, body: c.body ?? null, icon: c.icon ?? null }).catch(() => {});
    const cfgNow = useApp.getState().config;
    if (cfgNow?.general.dnd && c.kind !== "error") {
      if (c.kind !== "track") setBadge(++unread.current);
      return;
    }
    queue.current.push({ ...c, id: cardId.current++ });
    if (queue.current.length > 5) queue.current.splice(0, queue.current.length - 5);
    if (!cardRef.current) showNext();
  };
  useEffect(() => {
    if (!card) {
      if (queue.current.length) showNext();
      return;
    }
    const t = setTimeout(showNext, card.kind === "osd" ? 1400 : card.kind === "telegram" ? 5000 : 3000);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [card]);

  useEffect(() => {
    const un: Promise<() => void>[] = [];
    un.push(on<IslandNotify>("island://notify", (n) => pushCard(n)));
    un.push(
      on<{ minutes: number }>("island://timer", ({ minutes }) => {
        useTimer.getState().start(minutes * 60_000);
        pushCard({ kind: "timer", title: "Таймер запущен", body: `${minutes} мин` });
      }),
    );
    un.push(
      on<string[]>("hotkeys://errors", (errs) => pushCard({ kind: "error", title: "Хоткей не назначен", body: errs[0] })),
    );
    un.push(
      on<{ file: string; message: string }[]>("config://error", (errs) =>
        pushCard({ kind: "error", title: "Ошибка в файле настроек", body: `${errs[0]?.file?.split(/[\\/]/).pop()}: ${errs[0]?.message}` }),
      ),
    );
    un.push(
      on<string>("island://open-tab", (t) => {
        setYielding(false);
        setTab(t);
        setExpanded(true);
        clearTimeout(timers.current.close);
      }),
    );
    un.push(on("notif://read", () => (unread.current = 0, setBadge(0))));
    un.push(
      on<{ title: string; level: number }>("island://osd", (o) => {
        const c: Card = { kind: "osd", title: o.title, body: `${Math.round(o.level * 100)}%`, icon: o.level === 0 ? "VolumeX" : "Volume2", id: cardId.current++, level: o.level };
        if (cardRef.current?.kind === "osd" || !cardRef.current) {
          cardRef.current = c;
          setCard(c);
        } else queue.current.unshift(c);
      }),
    );
    const local = (e: Event) => pushCard((e as CustomEvent<IslandNotify>).detail);
    window.addEventListener("island-card", local);
    return () => {
      un.forEach((p) => p.then((f) => f()));
      window.removeEventListener("island-card", local);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const lastTrack = useRef<string | null>(null);
  useEffect(() => {
    if (!media?.available) return;
    if (lastTrack.current !== null && lastTrack.current !== media.track_key && config?.music.track_cards) {
      pushCard({ kind: "track", title: media.title, body: media.artist, cover: media.cover });
    }
    lastTrack.current = media.track_key;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [media?.track_key]);

  const focusOn = useRef(false);
  useEffect(() => {
    const want = !!timer.endAt && timer.label === "Помодоро" && config?.general.focus_dnd !== false;
    if (want && !focusOn.current && !config?.general.dnd) {
      focusOn.current = true;
      if (inTauri) invoke("cc_dnd", { on: true }).catch(() => {});
    } else if (!timer.endAt && timer.left <= 0 && focusOn.current) {
      focusOn.current = false;
      if (inTauri) invoke("cc_dnd", { on: false }).catch(() => {});
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [timer.endAt, timer.left, timer.label]);

  useFrame(!!timer.endAt, 2);
  useEffect(() => {
    if (timer.endAt && timerLeft(timer) <= 0) {
      const label = timer.label;
      useTimer.getState().reset();
      chime();
      pushCard({ kind: "timer", title: label ? `${label}: время вышло` : "Время вышло", body: "Таймер закончился" });
    }
  });

  useHitRects([islandRef], 6);

  const [yielding, setYielding] = useState(false);
  const [peek, setPeek] = useState(false);
  useEffect(() => {
    const un = on<boolean>("island://yield", (y) => {
      setYielding(y);
      if (y) {
        clearTimeout(timers.current.open);
        setHover(false);
      } else setPeek(false);
    });
    const un2 = on<boolean>("island://peek", setPeek);
    return () => {
      un.then((f) => f());
      un2.then((f) => f());
    };
  }, []);
  const openFromPeek = () => {
    if (!yielding) return;
    setPeek(false);
    setYielding(false);
    setExpanded(true);
    if (inTauri) invoke("island_set_open", { open: true }).catch(() => {});
  };
  useEffect(() => {
    if (inTauri) invoke("island_set_open", { open: expanded }).catch(() => {});
  }, [expanded]);

  const drag = useRef<{ x: number; y: number; started: boolean } | null>(null);
  const [dragging, setDragging] = useState(false);
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (expanded && !e.altKey)) return;
    drag.current = { x: e.screenX, y: e.screenY, started: false };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d || d.started || Math.hypot(e.screenX - d.x, e.screenY - d.y) < 6) return;
    d.started = true;
    setDragging(true);
    setExpanded(false);
    clearTimeout(timers.current.open);
    invoke("island_drag").catch(() => {});
  };
  useEffect(() => {
    const up = () => {
      if (drag.current?.started) window.setTimeout(() => setDragging(false), 400);
      drag.current = null;
    };
    window.addEventListener("pointerup", up);
    return () => window.removeEventListener("pointerup", up);
  }, []);

  const delay = config?.island.collapse_delay_ms ?? 400;
  const onEnter = () => {
    if (yielding) return;
    if (dragging || drag.current) return setHover(true);
    setHover(true);
    clearTimeout(timers.current.close);
    clearTimeout(timers.current.open);
    timers.current.open = window.setTimeout(() => setExpanded(true), 90);
  };
  const onLeave = () => {
    setHover(false);
    clearTimeout(timers.current.open);
    clearTimeout(timers.current.close);
    timers.current.close = window.setTimeout(() => setExpanded(false), delay);
  };

  const isl = config?.island;
  const tgOn = !!config?.telegram?.enabled;
  const tabs = useMemo(() => {
    const t = (isl?.tabs ?? ["home"]).filter((x) => TAB_NAMES[x]);
    return tgOn && !t.includes("telegram") ? [...t, "telegram"] : t;
  }, [isl?.tabs, tgOn]);
  if (!config || !isl) return null;

  const playing = !!media?.available && media.playing && isl.show.music;
  const timerActive = !!timer.endAt || timer.left > 0;
  const thin = isl.hide_mode === "always" && !hover && !card && !expanded;

  let w: number, h: number, r: number;
  if (expanded) {
    w = isl.expanded_width;
    h = isl.expanded_height;
    r = isl.radius + 6;
  } else if (card) {
    w = Math.max(isl.collapsed_width + 120, 360);
    h = 68;
    r = 34;
  } else if (thin) {
    w = 120;
    h = 6;
    r = 3;
  } else {
    w = isl.collapsed_width + (playing ? 40 : 0) + (timerActive && isl.show.timer ? 56 : 0);
    h = isl.collapsed_height;
    r = h / 2;
  }
  const season = seasonFor(isl.season);
  const justify = isl.position === "left" ? "flex-start" : isl.position === "right" ? "flex-end" : "center";
  const bottom = isl.position === "bottom";
  const pad = thin ? 0 : isl.offset_y;

  return (
    <div className="island-stage" style={{ justifyContent: justify, alignItems: bottom ? "flex-end" : "flex-start", paddingTop: bottom ? 0 : pad, paddingBottom: bottom ? pad : 0 }}>
      <ModHost target="island" />
      <motion.div
        ref={islandRef}
        className={"island glass" + (expanded ? " open" : "") + (thin ? " thin" : "") + (dragging ? " dragging" : "") + (isl.style && isl.style !== "default" ? " style-" + isl.style : "")}
        onMouseEnter={onEnter}
        onMouseLeave={onLeave}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onClick={openFromPeek}
        title={peek ? "Открыть остров" : undefined}
        initial={false}
        animate={{
          width: w,
          height: h,
          borderRadius: r,
          opacity: yielding ? (peek ? 0.95 : 0.25) : 1,
          y: yielding ? (bottom ? h - 6 : -(h + pad - (peek ? 16 : 6))) : 0,
        }}
        transition={card && !expanded ? CARD_SPRING : SPRING}
      >
        {season && !thin && <Decor season={season} width={w} height={h} open={expanded} />}
        <AnimatePresence mode="popLayout" initial={false}>
          {expanded ? (
            <motion.div
              key="panel"
              className="island-panel"
              initial={{ opacity: 0, filter: "blur(6px)" }}
              animate={{ opacity: 1, filter: "blur(0px)", transition: { delay: 0.08, duration: 0.18 } }}
              exit={{ opacity: 0, transition: { duration: 0.08 } }}
            >
              <div className="island-head">
                <div className="island-tabs">
                  {tabs.map((t) => (
                    <button key={t} className={"island-tab" + (t === tab ? " on" : "")} onClick={() => (setTab(t), t === "notifications" && (unread.current = 0, setBadge(0)))}>
                      {t === tab && <motion.span layoutId="tabpill" className="tab-pill" transition={SPRING} />}
                      <span className="tab-label">
                        <L name={TAB_NAMES[t].icon} size={15} />
                        {TAB_NAMES[t].label}
                        {t === "notifications" && badge > 0 && <span className="tab-badge">{badge}</span>}
                      </span>
                    </button>
                  ))}
                </div>
                <div className="spacer" />
                <HeadClock />
                <button className="btn small ghost icon" title="Настройки" onClick={() => api.openWindow("settings")}>
                  <L name="Settings" size={16} />
                </button>
              </div>
              <div className="island-body">
                <AnimatePresence mode="wait" initial={false}>
                  <motion.div
                    key={tab}
                    className="island-tab-body"
                    initial={{ opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -10 }}
                    transition={{ duration: 0.14 }}
                  >
                    <Suspense fallback={null}>
                      {tab === "home" && <HomeGrid blocks={isl.home} />}
                      {tab === "music" && <MusicTab />}
                      {tab === "weather" && <WeatherTab />}
                      {tab === "clipboard" && <ClipboardTab />}
                      {tab === "servers" && <ServersTab />}
                      {tab === "control" && <ControlTab />}
                      {tab === "notifications" && <NotificationsTab />}
                      {tab === "telegram" && <TelegramTab />}
                    </Suspense>
                  </motion.div>
                </AnimatePresence>
              </div>
            </motion.div>
          ) : card ? (
            <motion.div
              key={"card" + card.id}
              className="island-card"
              initial={{ opacity: 0, scale: 0.9 }}
              animate={{ opacity: 1, scale: 1, transition: { delay: 0.06 } }}
              exit={{ opacity: 0, scale: 0.95, transition: { duration: 0.1 } }}
              style={card.tg_chat != null ? { cursor: "pointer" } : undefined}
              onClick={() => {
                if (card.tg_chat == null) return;
                import("./TelegramTab").then((m) => m.openTgChat(card.tg_chat!));
                setYielding(false);
                setTab("telegram");
                setExpanded(true);
                clearTimeout(timers.current.close);
                showNext();
              }}
            >
              <CardIcon card={card} />
              <div className="grow">
                <div className="card-title ellipsis">{card.title}</div>
                {card.level !== undefined ? (
                  <div className="row" style={{ gap: 8 }}>
                    <div className="cc-bar grow" style={{ height: 6 }}><i style={{ width: `${card.level * 100}%` }} /></div>
                    <span className="num dim" style={{ fontSize: 12 }}>{card.body}</span>
                  </div>
                ) : (
                  card.body && <div className="card-body ellipsis">{card.body}</div>
                )}
              </div>
            </motion.div>
          ) : thin ? (
            <motion.div key="thin" />
          ) : (
            <motion.div
              key="collapsed"
              className="island-collapsed"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1, transition: { delay: 0.05 } }}
              exit={{ opacity: 0, transition: { duration: 0.06 } }}
            >
              <Collapsed media={media} weather={weather} timerActive={timerActive} badge={badge} />
            </motion.div>
          )}
        </AnimatePresence>
      </motion.div>
    </div>
  );
}

function HeadClock() {
  const now = useNow();
  return (
    <div className="num dim" style={{ fontSize: 13, marginRight: 4 }}>
      {now.toLocaleDateString("ru-RU", { weekday: "short", day: "numeric", month: "short" })} · {clock(now)}
    </div>
  );
}

function Collapsed({ media, weather, timerActive, badge }: { media: MediaState | null; weather: ReturnType<typeof useApp.getState>["weather"]; timerActive: boolean; badge: number }) {
  const isl = useApp((s) => s.config!.island);
  const music = useApp((s) => s.config!.music);
  const dnd = useApp((s) => !!s.config!.general.dnd);
  const now = useNow();
  const timer = useTimer();
  useFrame(timerActive && !!timer.endAt, 2);
  const playing = !!media?.available && media.playing && isl.show.music;
  return (
    <>
      {isl.show.time && <span className="num c-time">{clock(now)}</span>}
      {isl.show.timer && timerActive && (
        <span className="c-timer num">
          <span className="dot" />
          {fmtTime(timerLeft(timer))}
        </span>
      )}
      <span className="spacer" />
      {playing && (isl.visualizer !== false && music?.visualizer !== false ? (
        <span className="c-vis" title={`${media!.artist} — ${media!.title}`}>
          <Visualizer who="island" style="bars" bars={7} fps={30} />
        </span>
      ) : (
        <span className="eq" title={`${media!.artist} — ${media!.title}`}>
          {[0, 1, 2, 3].map((i) => (
            <i key={i} style={{ animationDelay: `${i * 0.13}s` }} />
          ))}
        </span>
      ))}
      {dnd && <span className="c-dnd" title="Не беспокоить"><L name="BellOff" size={13} />{badge > 0 && <b className="num">{badge}</b>}</span>}
      {isl.show.weather && weather && (
        <span className="c-weather num">
          <L name={weatherInfo(weather.code, weather.is_day).icon} size={15} />
          {Math.round(weather.temp)}°
        </span>
      )}
    </>
  );
}

function CardIcon({ card }: { card: Card }) {
  if (card.kind === "track") {
    return card.cover ? <img className="card-cover" src={card.cover} alt="" /> : <span className="card-ic"><L name="Music2" size={20} /></span>;
  }
  const icon = card.icon ?? ({ timer: "AlarmClock", error: "TriangleAlert", server: "Server", screenshot: "Camera", upload: "Upload", clipboard: "Clipboard" } as Record<string, string>)[card.kind] ?? "Bell";
  return (
    <span className={"card-ic" + (card.kind === "error" ? " err" : "")}>
      <L name={icon} size={20} />
    </span>
  );
}
