import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { L } from "../components/Icon";
import { TitleBar, toast, useConfirm } from "../components/ui";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore } from "../lib/store";
import "./tools.css";

interface Ghost {
  kind: string;
  name: string;
  path: string;
  title: string;
  pid: number;
  parent: string;
  at: number;
  lived_ms: number;
}

interface Locker {
  pid: number;
  name: string;
  path: string;
  service: string;
}

const demo: Ghost[] = [
  { kind: "process", name: "powershell.exe", path: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", title: "", pid: 8420, parent: "updater.exe", at: Date.now() - 4000, lived_ms: 640 },
  { kind: "window", name: "cmd.exe", path: "C:\\Windows\\System32\\cmd.exe", title: "C:\\Windows\\System32\\cmd.exe", pid: 9284, parent: "", at: Date.now() - 9000, lived_ms: 310 },
];

function time(t: number) {
  const d = new Date(t);
  return d.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" }) + "." + String(d.getMilliseconds()).padStart(3, "0");
}

export default function GhostWindow() {
  const [tab, setTab] = useState<"ghost" | "lock">("ghost");
  const [list, setList] = useState<Ghost[]>(inTauri ? [] : demo);
  const [file, setFile] = useState("");
  const [lockers, setLockers] = useState<Locker[] | null>(null);
  const [filter, setFilter] = useState("");
  const { ask, node } = useConfirm();

  const check = (p: string) => {
    if (!p) return;
    setFile(p);
    setTab("lock");
    setLockers(null);
    invoke<Locker[]>("file_lockers", { path: p }).then(setLockers).catch((e) => (toast(String(e), "err"), setLockers([])));
  };

  useEffect(() => {
    startStore().then(async () => {
      const p = await api.takePending();
      if (p) check(p);
      api.windowReady();
    });
    if (!inTauri) return;
    invoke<Ghost[]>("ghost_list").then(setList);
    invoke("ghost_watch", { on: true });
    const a = on<Ghost>("ghost://event", (g) => setList((l) => [g, ...l].slice(0, 300)));
    const b = on<string>("tool://arg", check);
    const drop = getCurrentWebview().onDragDropEvent((e) => e.payload.type === "drop" && e.payload.paths[0] && check(e.payload.paths[0]));
    return () => {
      invoke("ghost_watch", { on: false });
      a.then((f) => f());
      b.then((f) => f());
      drop.then((f) => f());
    };
  }, []);

  const shown = list.filter((g) => !filter || (g.name + g.title + g.path + g.parent).toLowerCase().includes(filter.toLowerCase()));

  return (
    <div className="appwin">
      {node}
      <TitleBar title="Монитор окон и файлов" />
      <div style={{ padding: 14, display: "flex", flexDirection: "column", gap: 10, height: "calc(100% - 44px)" }}>
        <div className="row" style={{ gap: 6 }}>
          <button className={"chip" + (tab === "ghost" ? " on" : "")} onClick={() => setTab("ghost")}><L name="ScanEye" size={14} /> Мелькнувшие</button>
          <button className={"chip" + (tab === "lock" ? " on" : "")} onClick={() => setTab("lock")}><L name="Lock" size={14} /> Кто держит файл</button>
          <span className="spacer" />
          {tab === "ghost" && (
            <>
              <input className="input" style={{ width: 200 }} placeholder="Фильтр" value={filter} onChange={(e) => setFilter(e.target.value)} />
              <button className="btn small ghost" onClick={() => (setList([]), invoke("ghost_clear"))}><L name="Trash2" size={14} /> Очистить</button>
            </>
          )}
        </div>
        {tab === "ghost" ? (
          <>
            <div className="dim" style={{ fontSize: 12.5 }}>Окна и процессы, которые прожили меньше 8 секунд. Список пишется, пока это окно открыто (или всегда, если включить в настройках). Процессы короче 0,2 с могут проскочить незамеченными.</div>
            <div className="scroll" style={{ flex: 1, overflow: "auto", display: "flex", flexDirection: "column", gap: 6 }}>
              {shown.length === 0 && <div className="empty" style={{ paddingTop: 60 }}><L name="ScanEye" size={26} /><div className="dim">Пока ничего не мелькало</div></div>}
              {shown.map((g, i) => (
                <div key={i} className="tile" style={{ padding: "10px 12px", display: "flex", gap: 12, alignItems: "center" }}>
                  <L name={g.kind === "window" ? "AppWindow" : "SquareTerminal"} size={20} />
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="ellipsis" style={{ fontWeight: 600 }}>{g.name || "без имени"}{g.title && <span className="dim" style={{ fontWeight: 400 }}> · {g.title}</span>}</div>
                    <div className="dim ellipsis num" style={{ fontSize: 12 }}>
                      {time(g.at)} · PID {g.pid} · жил {g.lived_ms < 1000 ? `${g.lived_ms} мс` : `${(g.lived_ms / 1000).toFixed(1)} с`}{g.parent && ` · запустил ${g.parent}`}
                    </div>
                    {g.path && <div className="dim ellipsis mono" style={{ fontSize: 11.5 }}>{g.path}</div>}
                  </div>
                  {g.path && <button className="btn small" title="Показать файл" onClick={() => invoke("fs_reveal", { path: g.path }).catch(() => {})}><L name="FolderOpen" size={14} /></button>}
                </div>
              ))}
            </div>
          </>
        ) : (
          <>
            <div className="row" style={{ gap: 8 }}>
              <input className="input mono grow" placeholder="Путь к файлу или папке, или перетащи его сюда" value={file} onChange={(e) => setFile(e.target.value)} onKeyDown={(e) => e.key === "Enter" && check(file)} />
              <button className="btn small" onClick={async () => {
                if (!inTauri) return;
                const p = await openDialog({});
                if (typeof p === "string") check(p);
              }}>Обзор</button>
              <button className="btn small primary" onClick={() => check(file)}>Проверить</button>
            </div>
            <div className="scroll" style={{ flex: 1, overflow: "auto", display: "flex", flexDirection: "column", gap: 6 }}>
              {lockers === null && file && <div className="dim">Проверяю…</div>}
              {lockers?.length === 0 && <div className="empty" style={{ paddingTop: 40 }}><L name="Check" size={26} /><div>Файл никто не держит</div></div>}
              {lockers?.map((l) => (
                <div key={l.pid} className="tile" style={{ padding: "10px 12px", display: "flex", gap: 12, alignItems: "center" }}>
                  <L name="Lock" size={18} />
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 600 }}>{l.name || "Процесс"} <span className="dim num" style={{ fontWeight: 400 }}>PID {l.pid}</span>{l.service && <span className="dim"> · служба {l.service}</span>}</div>
                    {l.path && <div className="dim ellipsis mono" style={{ fontSize: 11.5 }}>{l.path}</div>}
                  </div>
                  <button className="btn small danger" onClick={async () => {
                    if (!(await ask(`Завершить «${l.name || l.pid}»? Несохранённые данные в этой программе пропадут.`))) return;
                    invoke("process_kill", { pid: l.pid }).then(() => (toast("Процесс завершён"), check(file))).catch((e) => toast(String(e), "err"));
                  }}>Завершить</button>
                </div>
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
