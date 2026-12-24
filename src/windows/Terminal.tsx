// SSH-терминал во вкладках: xterm.js, цвета под тему, сохранённые команды, переподключение.
import { FitAddon } from "@xterm/addon-fit";
import { Terminal as XTerm } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useRef, useState } from "react";
import { HostKeyDialog } from "../components/HostKeyDialog";
import { L } from "../components/Icon";
import { TitleBar, toast } from "../components/ui";
import { api, on } from "../lib/ipc";
import { srv, withHostKey } from "../lib/servers";
import { startStore, useApp } from "../lib/store";
import { uid } from "../lib/util";
import "./tools.css";

interface Tab {
  key: string;
  server: string;
  title: string;
  command?: string;
  termId?: string;
  status: "connecting" | "open" | "closed" | "error";
  error?: string;
}

function cssVar(name: string) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function xtermTheme() {
  const light = document.documentElement.dataset.mode === "light";
  return {
    background: "#00000000",
    foreground: cssVar("--text") || (light ? "#15151c" : "#f4f4f8"),
    cursor: cssVar("--accent") || "#7c5cff",
    selectionBackground: light ? "#7c5cff44" : "#7c5cff66",
    black: light ? "#3b3b46" : "#1e1e28",
    brightBlack: "#6b6b7b",
    red: "#f87171", green: "#34d399", yellow: "#fbbf24", blue: "#60a5fa", magenta: "#c084fc", cyan: "#22d3ee",
    white: light ? "#4b4b55" : "#e5e5ef", brightWhite: light ? "#15151c" : "#ffffff",
    brightRed: "#fca5a5", brightGreen: "#6ee7b7", brightYellow: "#fde68a", brightBlue: "#93c5fd", brightMagenta: "#d8b4fe", brightCyan: "#67e8f9",
  };
}

const terms = new Map<string, { term: XTerm; fit: FitAddon }>();

function decode(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export default function TerminalWindow() {
  const config = useApp((s) => s.config);
  const servers = config?.servers.list ?? [];
  const snippets = config?.servers.snippets ?? [];
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;
  const [prompt, setPrompt] = useState<{ title: string; resolve: (v: string | null) => void } | null>(null);
  const ask = (title: string) => new Promise<string | null>((resolve) => setPrompt({ title, resolve }));

  useEffect(() => {
    startStore().then(async () => {
      api.windowReady();
      const p = await api.takePending();
      if (p) openTab(p);
    });
    const un = [
      on<string>("tool://arg", (id) => openTab(id)),
      on<{ id: string; data: string }>("ssh://data", ({ id, data }) => {
        const t = tabsRef.current.find((x) => x.termId === id);
        if (t) terms.get(t.key)?.term.write(decode(data));
      }),
      on<{ id: string; status: number | null }>("ssh://closed", ({ id, status }) => {
        setTabs((ts) => ts.map((t) => (t.termId === id ? { ...t, status: "closed", error: status !== null && status !== 0 ? `код выхода ${status}` : undefined } : t)));
      }),
    ];
    return () => un.forEach((p) => p.then((f) => f()));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Перекрашиваем терминалы при смене темы.
  useEffect(() => {
    const t = setTimeout(() => terms.forEach(({ term }) => (term.options.theme = xtermTheme())), 50);
    return () => clearTimeout(t);
  }, [config?.general]);

  const openTab = (serverId: string, command?: string, title?: string) => {
    const s = useApp.getState().config?.servers.list.find((x) => x.id === serverId);
    if (!s) return toast("Сервер не найден", "err");
    const key = uid("tab");
    setTabs((ts) => [...ts, { key, server: s.id, title: title ?? s.name, command, status: "connecting" }]);
    setActive(key);
  };

  const connect = async (tab: Tab) => {
    const entry = terms.get(tab.key);
    if (!entry) return;
    const s = useApp.getState().config?.servers.list.find((x) => x.id === tab.server);
    setTabs((ts) => ts.map((t) => (t.key === tab.key ? { ...t, status: "connecting", error: undefined } : t)));
    entry.term.writeln(`\x1b[2mПодключаюсь к ${s?.host ?? tab.server}…\x1b[0m`);
    try {
      const termId = await withHostKey(tab.server, s?.name ?? tab.server, () => srv.termOpen(tab.server, entry.term.cols, entry.term.rows, tab.command));
      setTabs((ts) => ts.map((t) => (t.key === tab.key ? { ...t, termId, status: "open" } : t)));
      entry.term.focus();
    } catch (e) {
      entry.term.writeln(`\r\n\x1b[31m${String(e)}\x1b[0m`);
      setTabs((ts) => ts.map((t) => (t.key === tab.key ? { ...t, status: "error", error: String(e) } : t)));
    }
  };

  const closeTab = (key: string) => {
    const t = tabs.find((x) => x.key === key);
    if (t?.termId) srv.termClose(t.termId);
    terms.get(key)?.term.dispose();
    terms.delete(key);
    const rest = tabs.filter((x) => x.key !== key);
    setTabs(rest);
    if (active === key) setActive(rest[rest.length - 1]?.key ?? null);
  };

  const activeTab = tabs.find((t) => t.key === active);
  const send = (text: string) => {
    if (activeTab?.termId && activeTab.status === "open") srv.termWrite(activeTab.termId, text);
    else toast("Сначала открой терминал сервера", "err");
  };

  const restartService = async () => {
    if (!activeTab) return;
    const name = await ask("Какую службу перезапустить? (например, nginx)");
    if (!name) return;
    try {
      const r = await srv.exec(activeTab.server, `sudo -n systemctl restart ${shellQuote(name)} && systemctl is-active ${shellQuote(name)}`);
      if (r.code === 0) toast(`${name}: ${r.out.trim()}`);
      else toast(r.out.includes("password") ? "Нужен sudo без пароля — или выполни в терминале" : r.out.trim() || `Ошибка ${r.code}`, "err");
    } catch (e) {
      toast(String(e), "err");
    }
  };

  return (
    <div className="appwin tool">
      <TitleBar title="Терминал">
        <div className="tabs-strip">
          {tabs.map((t) => (
            <div key={t.key} className={"ttab" + (t.key === active ? " on" : "")} onClick={() => setActive(t.key)}>
              <span className={"st " + t.status} />
              <span className="ellipsis">{t.title}</span>
              <button className="x" onClick={(e) => (e.stopPropagation(), closeTab(t.key))}>
                <L name="X" size={12} />
              </button>
            </div>
          ))}
        </div>
      </TitleBar>
      <div className="tool-body">
        <aside className="tool-side scroll">
          <div className="label">Серверы</div>
          {servers.map((s) => (
            <button key={s.id} className="side-item" onClick={() => openTab(s.id)} title="Новая вкладка">
              <span className="dot" style={{ background: s.color || "var(--accent)" }} />
              <span className="ellipsis">{s.name}</span>
            </button>
          ))}
          {servers.length === 0 && (
            <button className="btn small" onClick={() => api.openWindow("settings", "servers")}>Добавить сервер</button>
          )}
          {activeTab && (
            <>
              <div className="label" style={{ marginTop: 14 }}>Быстро</div>
              <button className="side-item" onClick={() => send("df -h\r")}><L name="HardDrive" size={15} /> Свободное место</button>
              <button className="side-item" onClick={restartService}><L name="RotateCcw" size={15} /> Перезапуск службы</button>
              <button
                className="side-item"
                onClick={async () => {
                  const name = await ask("Логи какой службы смотреть? (пусто — все)");
                  if (name === null) return;
                  openTab(activeTab.server, name ? `journalctl -f -n 100 -u ${shellQuote(name)}` : "journalctl -f -n 100", `Логи ${name || "системы"}`);
                }}
              >
                <L name="ListMusic" size={15} /> Логи в реальном времени
              </button>
              <button className="side-item" onClick={() => api.openWindow("files", activeTab.server)}><L name="FolderTree" size={15} /> Файлы</button>
            </>
          )}
          {snippets.length > 0 && <div className="label" style={{ marginTop: 14 }}>Команды</div>}
          {snippets.map((sn) => (
            <button key={sn.id} className="side-item" title={sn.command} onClick={() => send(sn.command + "\r")}>
              <L name="Zap" size={15} /> <span className="ellipsis">{sn.name || sn.command}</span>
            </button>
          ))}
        </aside>
        <main className="term-area">
          {tabs.length === 0 && (
            <div className="empty" style={{ paddingTop: 120 }}>
              <L name="SquareTerminal" size={36} />
              <div style={{ marginTop: 8 }}>Выбери сервер слева — откроется вкладка терминала</div>
            </div>
          )}
          {tabs.map((t) => (
            <TermPane key={t.key} tab={t} visible={t.key === active} onReady={() => connect(t)} />
          ))}
          <AnimatePresence>
            {activeTab && (activeTab.status === "closed" || activeTab.status === "error") && (
              <motion.div className="term-overlay glass" initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
                <span>{activeTab.status === "closed" ? "Соединение закрыто" : "Не удалось подключиться"}{activeTab.error ? ` (${activeTab.error.slice(0, 80)})` : ""}</span>
                <button className="btn small primary" onClick={() => connect(activeTab)}>
                  <L name="RefreshCw" size={14} /> Переподключить
                </button>
              </motion.div>
            )}
          </AnimatePresence>
        </main>
      </div>
      <AnimatePresence>
        {prompt && (
          <motion.div className="confirm-veil" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <motion.form
              className="confirm glass"
              initial={{ scale: 0.92 }}
              animate={{ scale: 1 }}
              onSubmit={(e) => {
                e.preventDefault();
                const v = (new FormData(e.currentTarget).get("v") as string) ?? "";
                prompt.resolve(v.trim());
                setPrompt(null);
              }}
            >
              <div style={{ marginBottom: 10 }}>{prompt.title}</div>
              <input name="v" className="input mono" autoFocus />
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 12 }}>
                <button type="button" className="btn" onClick={() => (prompt.resolve(null), setPrompt(null))}>Отмена</button>
                <button type="submit" className="btn primary">OK</button>
              </div>
            </motion.form>
          </motion.div>
        )}
      </AnimatePresence>
      <HostKeyDialog />
    </div>
  );
}

function shellQuote(s: string) {
  return /^[A-Za-z0-9@._:-]+$/.test(s) ? s : `'${s.replace(/'/g, `'\\''`)}'`;
}

function TermPane({ tab, visible, onReady }: { tab: Tab; visible: boolean; onReady: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const tabRef = useRef(tab);
  tabRef.current = tab;
  useEffect(() => {
    if (!box.current) return;
    const term = new XTerm({
      fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, monospace',
      fontSize: 14,
      cursorBlink: true,
      allowTransparency: true,
      theme: xtermTheme(),
      scrollback: 5000,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(box.current);
    fit.fit();
    terms.set(tab.key, { term, fit });
    term.onData((d) => {
      const t = tabRef.current;
      if (t.termId && t.status === "open") srv.termWrite(t.termId, d);
    });
    term.onResize(({ cols, rows }) => {
      const t = tabRef.current;
      if (t.termId && t.status === "open") srv.termResize(t.termId, cols, rows);
    });
    // Ctrl+Shift+C / Ctrl+Shift+V — копировать и вставить.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type === "keydown" && e.ctrlKey && e.shiftKey && e.code === "KeyC") {
        navigator.clipboard.writeText(term.getSelection());
        return false;
      }
      if (e.type === "keydown" && e.ctrlKey && e.shiftKey && e.code === "KeyV") {
        navigator.clipboard.readText().then((t) => {
          const cur = tabRef.current;
          if (cur.termId) srv.termWrite(cur.termId, t);
        });
        return false;
      }
      return true;
    });
    const ro = new ResizeObserver(() => {
      try {
        fit.fit();
      } catch {
        /* окно скрыто */
      }
    });
    ro.observe(box.current);
    onReady();
    return () => ro.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (visible) {
      const e = terms.get(tab.key);
      setTimeout(() => {
        e?.fit.fit();
        e?.term.focus();
      }, 20);
    }
  }, [visible, tab.key]);
  return <div ref={box} className="term-pane" style={{ display: visible ? "block" : "none" }} />;
}
