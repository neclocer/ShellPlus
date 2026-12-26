import { motion } from "framer-motion";
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { api, inTauri, invoke, on } from "../../lib/ipc";
import { useApp } from "../../lib/store";
import { useStats } from "../../lib/stats";
import { fmtTime, useNow } from "../../lib/util";

interface CC {
  wifi: boolean | null;
  bluetooth: boolean | null;
  mic_muted: boolean | null;
  volume: number;
  muted: boolean;
  dnd: boolean;
  battery: number | null;
  on_battery: boolean;
  sleep_timer: { action: string; at: number } | null;
}

interface Session {
  pid: number;
  name: string;
  exe: string;
  volume: number;
  muted: boolean;
  active: boolean;
}

interface Device {
  id: string;
  name: string;
  default: boolean;
}

const demoCC: CC = { wifi: true, bluetooth: false, mic_muted: false, volume: 0.42, muted: false, dnd: false, battery: 78, on_battery: false, sleep_timer: null };
const demoSessions: Session[] = [
  { pid: 1, name: "Spotify", exe: "", volume: 0.8, muted: false, active: true },
  { pid: 2, name: "Discord", exe: "", volume: 0.55, muted: false, active: true },
  { pid: 3, name: "Chrome", exe: "", volume: 1, muted: true, active: false },
];

const builtin = (name: string, arg?: string) => api.runAction({ type: "builtin", name, arg }).catch((e) => api.log("warn", String(e)));

export function ControlTab() {
  const [cc, setCc] = useState<CC | null>(inTauri ? null : demoCC);
  const [sessions, setSessions] = useState<Session[]>(inTauri ? [] : demoSessions);
  const [devices, setDevices] = useState<Device[]>(inTauri ? [] : [{ id: "a", name: "Динамики (Realtek)", default: true }, { id: "b", name: "Наушники AirPods", default: false }]);
  const [devOpen, setDevOpen] = useState(false);
  const [bright, setBright] = useState<number | null>(inTauri ? null : 70);
  const stats = useStats();
  const [err, setErr] = useState("");
  const theme = useApp((s) => s.config?.general.theme);
  const wallpaper = useApp((s) => !!s.config?.wallpaper.enabled);

  const load = () => {
    if (!inTauri) return;
    invoke<CC>("cc_status").then(setCc).catch(() => {});
    invoke<Session[]>("audio_sessions").then(setSessions).catch(() => {});
  };
  useEffect(() => {
    load();
    if (inTauri) {
      invoke<Device[]>("audio_devices").then(setDevices).catch(() => {});
      invoke<number | null>("cc_brightness_get").then(setBright).catch(() => {});
    }
    const t = setInterval(load, 2000);
    const un2 = on("cc://sleep", load);
    return () => {
      clearInterval(t);
      un2.then((f) => f());
    };
  }, []);

  const flash = (e: unknown) => {
    setErr(String(e));
    setTimeout(() => setErr(""), 3500);
  };
  const radio = (kind: "wifi" | "bluetooth", v: boolean) => {
    setCc((c) => (c ? { ...c, [kind]: v } : c));
    invoke("cc_radio", { kind, on: v }).catch(flash).finally(load);
  };

  const tiles: { id: string; icon: string; label: string; on: boolean | null; click: () => void; ctx?: () => void }[] = [
    { id: "wifi", icon: cc?.wifi === false ? "WifiOff" : "Wifi", label: "Wi‑Fi", on: cc?.wifi ?? null, click: () => cc?.wifi != null && radio("wifi", !cc.wifi), ctx: () => invoke("sys_open", { kind: "network" }) },
    { id: "bt", icon: cc?.bluetooth ? "Bluetooth" : "BluetoothOff", label: "Bluetooth", on: cc?.bluetooth ?? null, click: () => cc?.bluetooth != null && radio("bluetooth", !cc.bluetooth), ctx: () => api.runAction({ type: "open", path: "ms-settings:bluetooth" }) },
    { id: "dnd", icon: cc?.dnd ? "BellOff" : "Bell", label: "Не беспокоить", on: !!cc?.dnd, click: () => invoke("cc_dnd", { on: !cc?.dnd }).then(load).catch(flash) },
    { id: "mic", icon: cc?.mic_muted ? "MicOff" : "Mic", label: cc?.mic_muted ? "Микрофон выкл." : "Микрофон", on: cc?.mic_muted === null ? null : !cc?.mic_muted, click: () => invoke("cc_mic", { muted: !cc?.mic_muted }).then(load).catch(flash) },
    { id: "theme", icon: theme === "light" ? "Sun" : "Moon", label: theme === "light" ? "Светлая тема" : "Тёмная тема", on: theme !== "light", click: () => builtin("theme_toggle") },
    { id: "wall", icon: "Image", label: "Живые обои", on: wallpaper, click: () => builtin("wallpaper_toggle") },
  ];

  const vol = cc?.volume ?? 0;
  const def = devices.find((d) => d.default);
  return (
    <div className="cc">
      <div className="cc-left">
        <div className="cc-tiles">
          {tiles.map((t) => (
            <motion.button
              key={t.id}
              className={"cc-tile" + (t.on ? " on" : "") + (t.on === null ? " na" : "")}
              whileTap={{ scale: 0.94 }}
              onClick={t.click}
              onContextMenu={(e) => (e.preventDefault(), t.ctx?.())}
              title={t.on === null ? "Не найдено на этом компьютере" : t.label}
            >
              <L name={t.icon} size={18} />
              <span className="ellipsis">{t.label}</span>
            </motion.button>
          ))}
        </div>
        <div className="cc-slider">
          <button className="sys-btn" onClick={() => invoke("sys_toggle_mute").then(load)} title="Звук вкл/выкл">
            <L name={cc?.muted || vol === 0 ? "VolumeX" : "Volume2"} size={17} />
          </button>
          <input type="range" min={0} max={100} value={Math.round(vol * 100)} onChange={(e) => {
            const v = Number(e.target.value) / 100;
            setCc((c) => (c ? { ...c, volume: v, muted: false } : c));
            invoke("sys_set_volume", { level: v });
          }} />
          <span className="num dim">{Math.round(vol * 100)}</span>
        </div>
        <div className="cc-slider">
          <span className="sys-btn"><L name="Sun" size={17} /></span>
          {bright === null ? (
            <div className="row grow" style={{ gap: 6 }}>
              <button className="btn small" onClick={() => builtin("brightness_down")}>Темнее</button>
              <button className="btn small" onClick={() => builtin("brightness_up")}>Ярче</button>
            </div>
          ) : (
            <>
              <input type="range" min={0} max={100} value={bright} onChange={(e) => setBright(Number(e.target.value))} onPointerUp={() => invoke("cc_brightness_set", { level: bright }).catch(flash)} />
              <span className="num dim">{bright}</span>
            </>
          )}
        </div>
        <div className="cc-device">
          <button className="cc-dev-btn" onClick={() => setDevOpen(!devOpen)}>
            <L name="Headphones" size={15} />
            <span className="ellipsis grow">{def?.name ?? "Устройство вывода"}</span>
            <L name={devOpen ? "ChevronUp" : "ChevronDown"} size={14} />
          </button>
          {devOpen && (
            <div className="cc-dev-list">
              {devices.map((d) => (
                <button key={d.id} className={d.default ? "on" : ""} onClick={() => invoke("audio_set_default", { id: d.id }).then(() => invoke<Device[]>("audio_devices").then(setDevices)).catch(flash).finally(() => setDevOpen(false))}>
                  {d.default ? <L name="Check" size={14} /> : <span style={{ width: 14 }} />} <span className="ellipsis">{d.name}</span>
                </button>
              ))}
              {devices.length === 0 && <div className="dim" style={{ padding: 8, fontSize: 12 }}>Устройства не найдены</div>}
            </div>
          )}
        </div>
        <SleepTimer timer={cc?.sleep_timer ?? null} onChange={load} />
        {err && <div className="cc-err">{err}</div>}
      </div>
      <div className="cc-right">
        <div className="cc-title dim">Громкость программ</div>
        <div className="cc-sessions scroll">
          {sessions.length === 0 && <div className="dim" style={{ fontSize: 12.5, padding: "6px 2px" }}>Сейчас ни одна программа не играет звук</div>}
          {sessions.map((s) => (
            <AppVolume key={s.pid} s={s} onChange={(p) => setSessions((list) => list.map((x) => (x.pid === s.pid ? { ...x, ...p } : x)))} />
          ))}
        </div>
        <div className="cc-stats">
          <Meter label="ЦП" v={(stats?.cpu ?? 0) / 100} />
          <Meter label="ГП" v={stats?.gpu == null ? null : stats.gpu / 100} />
          <Meter label="ОЗУ" v={stats ? stats.mem_used / Math.max(1, stats.mem_total) : 0} />
          {cc?.battery != null && <Meter label={cc.on_battery ? "Батарея" : "Заряд"} v={cc.battery / 100} />}
        </div>
        <div className="cc-power">
          <button className="sys-btn" title="Рабочий стол слева" onClick={() => builtin("desktop_prev")}><L name="ChevronLeft" size={16} /></button>
          <button className="sys-btn" title="Все окна и рабочие столы" onClick={() => builtin("task_view")}><L name="PanelsTopLeft" size={16} /></button>
          <button className="sys-btn" title="Рабочий стол справа" onClick={() => builtin("desktop_next")}><L name="ChevronRight" size={16} /></button>
          <button className="sys-btn" title="Новый рабочий стол" onClick={() => builtin("desktop_new")}><L name="Plus" size={16} /></button>
          <span className="spacer" />
          <button className="sys-btn" title="Пипетка" onClick={() => builtin("color_picker")}><L name="Pipette" size={16} /></button>
          <button className="sys-btn" title="Заблокировать" onClick={() => builtin("lock")}><L name="Lock" size={16} /></button>
          <button className="sys-btn" title="Сон" onClick={() => builtin("sleep")}><L name="Moon" size={16} /></button>
          <Confirm icon="Power" title="Выключение" run={() => builtin("shutdown")} />
        </div>
      </div>
    </div>
  );
}

function AppVolume({ s, onChange }: { s: Session; onChange: (p: Partial<Session>) => void }) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    if (!inTauri || !s.exe) return;
    invoke<string | null>("app_icon", { path: s.exe, hwnd: null, aumid: null }).then(setIcon).catch(() => {});
  }, [s.exe]);
  return (
    <div className={"cc-app" + (s.active ? "" : " idle")}>
      <button className="cc-app-ic" title={s.muted ? "Включить звук" : "Выключить звук"} onClick={() => (onChange({ muted: !s.muted }), invoke("audio_session_set", { pid: s.pid, muted: !s.muted }))}>
        {icon ? <img src={icon} alt="" /> : <span>{s.name.slice(0, 1).toUpperCase()}</span>}
        {s.muted && <i className="cc-mute"><L name="VolumeX" size={11} /></i>}
      </button>
      <div className="grow" style={{ minWidth: 0 }}>
        <div className="ellipsis" style={{ fontSize: 12.5 }}>{s.name}</div>
        <input type="range" min={0} max={100} value={Math.round(s.volume * 100)} onChange={(e) => {
          const v = Number(e.target.value) / 100;
          onChange({ volume: v, muted: false });
          invoke("audio_session_set", { pid: s.pid, volume: v, muted: false });
        }} />
      </div>
      <span className="num dim" style={{ width: 26, textAlign: "right", fontSize: 11.5 }}>{Math.round(s.volume * 100)}</span>
    </div>
  );
}

function Meter({ label, v }: { label: string; v: number | null }) {
  const p = v === null ? 0 : Math.max(0, Math.min(1, v));
  return (
    <div className="cc-meter" title={v === null ? "Нет данных" : `${Math.round(p * 100)}%`}>
      <div className="row" style={{ justifyContent: "space-between", fontSize: 11 }}>
        <span className="dim">{label}</span>
        <span className="num">{v === null ? "—" : Math.round(p * 100) + "%"}</span>
      </div>
      <div className="cc-bar"><i style={{ width: `${p * 100}%`, background: p > 0.85 ? "var(--danger, #f87171)" : undefined }} /></div>
    </div>
  );
}

function Confirm({ icon, title, run }: { icon: string; title: string; run: () => void }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 3000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <button className={"sys-btn" + (armed ? " armed" : "")} title={armed ? `Нажми ещё раз: ${title.toLowerCase()}` : title} onClick={() => (armed ? (setArmed(false), run()) : setArmed(true))}>
      <L name={icon} size={16} />
    </button>
  );
}

const SLEEP_ACTIONS = [
  { id: "pause", label: "Пауза музыки" },
  { id: "sleep", label: "Сон" },
  { id: "shutdown", label: "Выключить" },
  { id: "lock", label: "Блокировка" },
];

function SleepTimer({ timer, onChange }: { timer: { action: string; at: number } | null; onChange: () => void }) {
  const [action, setAction] = useState("pause");
  const now = useNow(timer ? 1000 : 0);
  if (timer) {
    const left = timer.at - now.getTime();
    return (
      <div className="cc-sleep on">
        <L name="Moon" size={15} />
        <span className="grow">{SLEEP_ACTIONS.find((a) => a.id === timer.action)?.label ?? "Сон"} через <b className="num">{fmtTime(left)}</b></span>
        <button className="btn small ghost" onClick={() => invoke("sleep_timer_cancel").then(onChange)}>Отменить</button>
      </div>
    );
  }
  return (
    <div className="cc-sleep">
      <L name="Hourglass" size={15} />
      <select value={action} onChange={(e) => setAction(e.target.value)}>
        {SLEEP_ACTIONS.map((a) => <option key={a.id} value={a.id}>{a.label}</option>)}
      </select>
      {[15, 30, 60, 90].map((m) => (
        <button key={m} className="btn small" onClick={() => invoke("sleep_timer_set", { minutes: m, action }).then(onChange).catch(() => {})}>{m}</button>
      ))}
    </div>
  );
}

export function ControlBlock() {
  const [cc, setCc] = useState<CC | null>(inTauri ? null : demoCC);
  const load = () => inTauri && invoke<CC>("cc_status").then(setCc).catch(() => {});
  useEffect(() => {
    load();
    const t = setInterval(load, 3000);
    return () => clearInterval(t);
  }, []);
  const items = [
    { icon: cc?.wifi === false ? "WifiOff" : "Wifi", on: !!cc?.wifi, run: () => cc?.wifi != null && invoke("cc_radio", { kind: "wifi", on: !cc.wifi }).finally(load) },
    { icon: cc?.bluetooth ? "Bluetooth" : "BluetoothOff", on: !!cc?.bluetooth, run: () => cc?.bluetooth != null && invoke("cc_radio", { kind: "bluetooth", on: !cc.bluetooth }).finally(load) },
    { icon: cc?.dnd ? "BellOff" : "Bell", on: !!cc?.dnd, run: () => invoke("cc_dnd", { on: !cc?.dnd }).finally(load) },
    { icon: cc?.mic_muted ? "MicOff" : "Mic", on: cc?.mic_muted === false, run: () => invoke("cc_mic", { muted: !cc?.mic_muted }).finally(load) },
  ];
  return (
    <div className="cc-block">
      {items.map((it, i) => (
        <button key={i} className={"cc-tile mini" + (it.on ? " on" : "")} onClick={it.run}>
          <L name={it.icon} size={18} />
        </button>
      ))}
    </div>
  );
}
