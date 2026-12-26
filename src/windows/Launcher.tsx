import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useMemo, useRef, useState } from "react";
import { L } from "../components/Icon";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore } from "../lib/store";
import type { LaunchEntry } from "../lib/types";
import "./launcher.css";

const KIND_LABEL: Record<string, string> = {
  app: "Программа",
  setting: "Параметры",
  action: "ShellPlus",
  profile: "Профиль",
  window: "Окно",
  calc: "Калькулятор",
  web: "Интернет",
  url: "Сайт",
  file: "Файл",
  command: "Команда",
  server: "Сервер",
  snippet: "Сниппет",
  clip: "Буфер",
};

const FILTERS: { id: string; label: string; icon: string }[] = [
  { id: "", label: "Всё", icon: "Search" },
  { id: "app", label: "Программы", icon: "LayoutGrid" },
  { id: "window", label: "Окна", icon: "AppWindow" },
  { id: "setting", label: "Параметры", icon: "Settings" },
  { id: "action", label: "Действия", icon: "Sparkles" },
];

const demo: LaunchEntry[] = [
  { kind: "app", title: "Google Chrome", subtitle: "Программы", target: "", score: 0 },
  { kind: "app", title: "Visual Studio Code", subtitle: "Программы", target: "", score: 0 },
  { kind: "app", title: "Telegram", subtitle: "Приложение", target: "", score: 0 },
  { kind: "window", title: "ShellPlus — GitHub", subtitle: "Открытое окно · chrome", target: "1", score: 0, icon: "Globe" },
  { kind: "setting", title: "Звук", subtitle: "Windows", target: "ms-settings:sound", score: 0, icon: "Settings" },
  { kind: "profile", title: "Профиль: Музыка", subtitle: "Включить набор настроек", target: "p-muzika", score: 0, icon: "Music" },
];

function demoSearch(q: string): LaunchEntry[] {
  const m = q.match(/^[\d\s+\-*/().,^]+$/) && /[+\-*/^]/.test(q);
  const res: LaunchEntry[] = [];
  if (m) {
    try {
      const v = Function(`return (${q.replace(/\^/g, "**").replace(/,/g, ".")})`)();
      res.push({ kind: "calc", title: `= ${v}`, subtitle: "Enter — скопировать результат", target: String(v), score: 0, icon: "Calculator" });
    } catch {
      /* not math */
    }
  }
  const ql = q.toLowerCase();
  res.push(...demo.filter((d) => !q || d.title.toLowerCase().includes(ql)));
  if (q) res.push({ kind: "web", title: `Искать в интернете: ${q}`, subtitle: "Поисковик из настроек", target: "", score: -1, icon: "Search" });
  return res;
}

const iconCache = new Map<string, string | null>();
function EntryIcon({ e }: { e: LaunchEntry }) {
  const isPath = e.kind === "app" || (e.kind === "window" && !!e.icon && /[\\/]/.test(e.icon));
  const key = e.kind === "window" ? e.icon ?? "" : e.target + "|" + (e.aumid ?? "");
  const [src, setSrc] = useState<string | null>(iconCache.get(key) ?? null);
  useEffect(() => {
    if (!inTauri || !isPath || iconCache.has(key)) return;
    let alive = true;
    invoke<string | null>("app_icon", { path: e.kind === "window" ? e.icon : e.target.startsWith("shell:") ? "" : e.target, hwnd: e.kind === "window" ? Number(e.target) : null, aumid: e.aumid ?? null }).then((s) => {
      iconCache.set(key, s);
      if (alive) setSrc(s);
    });
    return () => {
      alive = false;
    };
  }, [key]);
  if (src) return <img src={src} alt="" />;
  return <L name={!isPath && e.icon ? e.icon : e.kind === "app" ? "AppWindow" : "Search"} size={18} />;
}

export default function Launcher() {
  const [q, setQ] = useState("");
  const [res, setRes] = useState<LaunchEntry[]>([]);
  const [sel, setSel] = useState(0);
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState(!inTauri);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const seq = useRef(0);

  useEffect(() => {
    startStore().then(() => api.windowReady());
    const a = on("launcher://open", () => {
      setOpen(true);
      setQ("");
      setFilter("");
      setSel(0);
      setTimeout(() => input.current?.focus(), 30);
    });
    const b = on("launcher://closed", () => setOpen(false));
    const c = on("launcher://indexed", () => search(q));
    const blur = () => inTauri && invoke("launcher_hide").catch(() => {});
    window.addEventListener("blur", blur);
    return () => {
      a.then((f) => f());
      b.then((f) => f());
      c.then((f) => f());
      window.removeEventListener("blur", blur);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const search = (text: string) => {
    const my = ++seq.current;
    if (!inTauri) return setRes(demoSearch(text));
    invoke<LaunchEntry[]>("launcher_search", { query: text }).then((r) => my === seq.current && setRes(r ?? []));
  };
  useEffect(() => {
    const t = setTimeout(() => search(q), q ? 40 : 0);
    setSel(0);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q, open]);

  const shown = useMemo(() => (filter ? res.filter((r) => r.kind === filter) : res), [res, filter]);

  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  const run = (e: LaunchEntry | undefined) => {
    if (!e) return;
    if (!inTauri) return;
    invoke("launcher_run", { entry: e }).catch((x) => api.log("warn", String(x)));
  };
  const onKey = (ev: React.KeyboardEvent) => {
    if (ev.key === "ArrowDown") (ev.preventDefault(), setSel((s) => Math.min(shown.length - 1, s + 1)));
    else if (ev.key === "ArrowUp") (ev.preventDefault(), setSel((s) => Math.max(0, s - 1)));
    else if (ev.key === "Enter") (ev.preventDefault(), run(shown[sel]));
    else if (ev.key === "Escape") (ev.preventDefault(), q ? setQ("") : inTauri && invoke("launcher_hide"));
    else if (ev.key === "Tab") {
      ev.preventDefault();
      const i = FILTERS.findIndex((f) => f.id === filter);
      setFilter(FILTERS[(i + (ev.shiftKey ? FILTERS.length - 1 : 1)) % FILTERS.length].id);
      setSel(0);
    }
  };

  return (
    <div className="launcher-stage">
      <AnimatePresence>
        {open && (
          <motion.div className="launcher glass" initial={{ opacity: 0, y: -14, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: -8 }} transition={{ type: "spring", stiffness: 520, damping: 36 }}>
            <div className="lc-search">
              <L name="Search" size={20} />
              <input ref={input} autoFocus value={q} placeholder="Программы, окна, 2+2, > команда, v буфер…" onChange={(e) => setQ(e.target.value)} onKeyDown={onKey} spellCheck={false} />
              {q && <button className="btn small ghost icon" onClick={() => setQ("")}><L name="X" size={14} /></button>}
            </div>
            <div className="lc-filters">
              {FILTERS.map((f) => (
                <button key={f.id} className={"chip" + (filter === f.id ? " on" : "")} onClick={() => (setFilter(f.id), setSel(0), input.current?.focus())}>
                  <L name={f.icon} size={13} /> {f.label}
                </button>
              ))}
            </div>
            <div className="lc-list scroll" ref={list}>
              {!q && shown.length > 0 && <div className="lc-group dim">Часто открываешь</div>}
              {shown.map((e, i) => (
                <div key={e.kind + e.target + i} data-i={i} className={"lc-row" + (i === sel ? " sel" : "")} onMouseMove={() => sel !== i && setSel(i)} onClick={() => run(e)}>
                  <span className="lc-ic"><EntryIcon e={e} /></span>
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="ellipsis lc-title">{e.title}</div>
                    <div className="ellipsis dim lc-sub">{e.subtitle}</div>
                  </div>
                  <span className="lc-kind dim">{KIND_LABEL[e.kind] ?? ""}</span>
                  {i === sel && <L name="CornerDownLeft" size={14} />}
                </div>
              ))}
              {shown.length === 0 && (
                <div className="empty" style={{ paddingTop: 40 }}>
                  <L name="Search" size={24} />
                  <div className="dim">{q ? "Ничего не нашлось" : "Начни печатать название программы"}</div>
                </div>
              )}
            </div>
            <div className="lc-foot dim">
              <span>↑↓ выбрать</span>
              <span>Enter открыть</span>
              <span>Tab раздел</span>
              <span>v текст — поиск по буферу</span>
              <span>Esc закрыть</span>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
