// Файлы серверов в духе FileZilla: слева компьютер, справа сервер, очередь передач внизу.
import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useRef, useState } from "react";
import { HostKeyDialog } from "../components/HostKeyDialog";
import { L } from "../components/Icon";
import { TitleBar, toast, useConfirm } from "../components/ui";
import { api, on } from "../lib/ipc";
import { fmtDate, fmtSize, srv, withHostKey, type FileEntry, type Listing } from "../lib/servers";
import { startStore, useApp } from "../lib/store";
import { uid } from "../lib/util";
import "./tools.css";

type Side = "local" | "remote";

interface Transfer {
  id: string;
  kind: "down" | "up";
  name: string;
  src: string;
  dstDir: string;
  server: string;
  status: "wait" | "run" | "done" | "error";
  done: number;
  total: number;
  speed: number;
  error?: string;
}

const DND = "application/x-shellplus-file";

function joinLocal(dir: string, name: string) {
  return dir.endsWith("\\") || dir.endsWith("/") ? dir + name : dir + (dir.includes("/") && !dir.includes("\\") ? "/" : "\\") + name;
}
function joinRemote(dir: string, name: string) {
  return dir.endsWith("/") ? dir + name : dir + "/" + name;
}
function parentRemote(p: string) {
  if (p === "/" || !p) return "/";
  const i = p.replace(/\/+$/, "").lastIndexOf("/");
  return i <= 0 ? "/" : p.slice(0, i);
}

export default function FilesWindow() {
  const config = useApp((s) => s.config);
  const servers = config?.servers.list ?? [];
  const [server, setServer] = useState<string>("");
  const [local, setLocal] = useState<Listing | null>(null);
  const [remote, setRemote] = useState<Listing | null>(null);
  const [remoteState, setRemoteState] = useState<"idle" | "loading" | "error">("idle");
  const [remoteErr, setRemoteErr] = useState("");
  const [sel, setSel] = useState<{ side: Side; name: string } | null>(null);
  const [queue, setQueue] = useState<Transfer[]>([]);
  const [menu, setMenu] = useState<{ x: number; y: number; side: Side; entry: FileEntry } | null>(null);
  const [renaming, setRenaming] = useState<{ side: Side; name: string } | null>(null);
  const confirm = useConfirm();
  const running = useRef(false);
  const serverName = servers.find((s) => s.id === server)?.name ?? server;

  const loadLocal = useCallback(async (path: string) => {
    try {
      setLocal(await srv.localList(path));
    } catch (e) {
      toast(String(e), "err");
    }
  }, []);

  const loadRemote = useCallback(
    async (path: string, srvId = server) => {
      if (!srvId) return;
      setRemoteState("loading");
      try {
        const name = useApp.getState().config?.servers.list.find((s) => s.id === srvId)?.name ?? srvId;
        setRemote(await withHostKey(srvId, name, () => srv.list(srvId, path)));
        setRemoteState("idle");
      } catch (e) {
        setRemoteErr(String(e));
        setRemoteState("error");
      }
    },
    [server],
  );

  useEffect(() => {
    startStore().then(async () => {
      api.windowReady();
      loadLocal("");
      const p = await api.takePending();
      const first = p || useApp.getState().config?.servers.list[0]?.id || "";
      if (first) {
        setServer(first);
        loadRemote("", first);
      }
    });
    const un = [
      on<string>("tool://arg", (id) => {
        setServer(id);
        loadRemote("", id);
      }),
      on<{ id: string; done: number; total: number; speed: number }>("sftp://progress", (p) =>
        setQueue((q) => q.map((t) => (t.id === p.id ? { ...t, done: p.done, total: p.total || t.total, speed: p.speed } : t))),
      ),
    ];
    return () => un.forEach((p) => p.then((f) => f()));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Очередь передач: по одной за раз.
  useEffect(() => {
    if (running.current) return;
    const next = queue.find((t) => t.status === "wait");
    if (!next) return;
    running.current = true;
    setQueue((q) => q.map((t) => (t.id === next.id ? { ...t, status: "run" } : t)));
    const job = next.kind === "down" ? srv.download(next.server, next.src, next.dstDir, next.id) : srv.upload(next.server, next.src, next.dstDir, next.id);
    job
      .then(() => {
        setQueue((q) => q.map((t) => (t.id === next.id ? { ...t, status: "done", done: t.total } : t)));
        if (next.kind === "down" && local) loadLocal(local.path);
        if (next.kind === "up" && remote) loadRemote(remote.path);
      })
      .catch((e) => setQueue((q) => q.map((t) => (t.id === next.id ? { ...t, status: "error", error: String(e) } : t))))
      .finally(() => {
        running.current = false;
        setQueue((q) => [...q]);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queue]);

  const enqueue = (kind: "down" | "up", entry: FileEntry) => {
    if (!local || !remote || !server) return;
    const src = kind === "down" ? joinRemote(remote.path, entry.name) : joinLocal(local.path, entry.name);
    const dstDir = kind === "down" ? local.path : remote.path;
    setQueue((q) => [...q, { id: uid("x"), kind, name: entry.name, src, dstDir, server, status: "wait", done: 0, total: entry.size, speed: 0 }]);
  };

  const open = (side: Side, e: FileEntry) => {
    if (side === "local") {
      if (e.is_dir) loadLocal(joinLocal(local!.path, e.name));
      else srv.localOp("open", joinLocal(local!.path, e.name)).catch((x) => toast(String(x), "err"));
    } else {
      if (e.is_dir) loadRemote(joinRemote(remote!.path, e.name));
      else
        srv
          .edit(server, joinRemote(remote!.path, e.name))
          .then(() => toast(`«${e.name}» открыт. При сохранении зальётся на сервер сам.`))
          .catch((x) => toast(String(x), "err"));
    }
  };

  const remove = async (side: Side, e: FileEntry) => {
    if (!(await confirm.ask(`Удалить «${e.name}»${e.is_dir ? " со всем содержимым" : ""}${side === "remote" ? " на сервере" : ""}?`))) return;
    try {
      if (side === "local") {
        await srv.localOp("rm", joinLocal(local!.path, e.name));
        loadLocal(local!.path);
      } else {
        await srv.op(server, e.is_dir ? "rmrf" : "rm", joinRemote(remote!.path, e.name));
        loadRemote(remote!.path);
      }
    } catch (x) {
      toast(String(x), "err");
    }
  };

  const rename = async (side: Side, from: string, to: string) => {
    setRenaming(null);
    if (!to || to === from) return;
    try {
      if (side === "local") {
        await srv.localOp("rename", joinLocal(local!.path, from), joinLocal(local!.path, to));
        loadLocal(local!.path);
      } else {
        await srv.op(server, "rename", joinRemote(remote!.path, from), joinRemote(remote!.path, to));
        loadRemote(remote!.path);
      }
    } catch (x) {
      toast(String(x), "err");
    }
  };

  const mkdir = async (side: Side) => {
    const name = window.prompt("Имя новой папки");
    if (!name) return;
    try {
      if (side === "local") {
        await srv.localOp("mkdir", joinLocal(local!.path, name));
        loadLocal(local!.path);
      } else {
        await srv.op(server, "mkdir", joinRemote(remote!.path, name));
        loadRemote(remote!.path);
      }
    } catch (x) {
      toast(String(x), "err");
    }
  };

  const chmod = async (e: FileEntry) => {
    const mode = window.prompt(`Права для «${e.name}» (восьмерично, например 644 или 755)`, "644");
    if (!mode) return;
    try {
      await srv.op(server, "chmod", joinRemote(remote!.path, e.name), mode);
      loadRemote(remote!.path);
    } catch (x) {
      toast(String(x), "err");
    }
  };

  const quick = async (cmd: string, label: string) => {
    try {
      const r = await srv.exec(server, cmd);
      toast(`${label}: ${r.out.trim().slice(0, 300)}`, r.code === 0 ? "info" : "err");
    } catch (x) {
      toast(String(x), "err");
    }
  };

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).tagName === "INPUT" || !sel) return;
      const list = sel.side === "local" ? local : remote;
      const entry = list?.entries.find((x) => x.name === sel.name);
      if (!entry) return;
      if (e.key === "Delete") remove(sel.side, entry);
      if (e.key === "F2") setRenaming(sel);
      if (e.key === "Enter") open(sel.side, entry);
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const panel = (side: Side) => {
    const list = side === "local" ? local : remote;
    const isRemote = side === "remote";
    return (
      <section
        className="fpanel"
        onDragOver={(e) => e.dataTransfer.types.includes(DND) && e.preventDefault()}
        onDrop={(e) => {
          const raw = e.dataTransfer.getData(DND);
          if (!raw) return;
          const { from, entry } = JSON.parse(raw) as { from: Side; entry: FileEntry };
          if (from === side) return;
          enqueue(from === "remote" ? "down" : "up", entry);
        }}
      >
        <div className="fpanel-head">
          {isRemote ? (
            <select className="input" style={{ width: 170 }} value={server} onChange={(e) => (setServer(e.target.value), loadRemote("", e.target.value))}>
              {servers.length === 0 && <option value="">нет серверов</option>}
              {servers.map((s) => (
                <option key={s.id} value={s.id}>{s.name}</option>
              ))}
            </select>
          ) : (
            <select className="input" style={{ width: 90 }} value="" onChange={(e) => e.target.value && loadLocal(e.target.value)}>
              <option value="">Диск</option>
              {(local?.drives ?? []).map((d) => (
                <option key={d} value={d}>{d}</option>
              ))}
            </select>
          )}
          <button className="btn small icon" title="Вверх" onClick={() => (isRemote ? loadRemote(parentRemote(remote?.path ?? "/")) : local?.parent && loadLocal(local.parent))}>
            <L name="ArrowUp" size={15} />
          </button>
          <input
            className="input mono path"
            key={list?.path}
            defaultValue={list?.path ?? ""}
            onKeyDown={(e) => e.key === "Enter" && (isRemote ? loadRemote((e.target as HTMLInputElement).value) : loadLocal((e.target as HTMLInputElement).value))}
          />
          <button className="btn small icon" title="Обновить" onClick={() => (isRemote ? loadRemote(remote?.path ?? "") : loadLocal(local?.path ?? ""))}>
            <L name="RefreshCw" size={15} />
          </button>
          <button className="btn small icon" title="Новая папка" onClick={() => mkdir(side)}>
            <L name="Plus" size={15} />
          </button>
        </div>
        <div className="frow fhead">
          <span className="c-name">Имя</span>
          <span className="c-size">Размер</span>
          <span className="c-date">Изменён</span>
          {isRemote && <span className="c-perm">Права</span>}
          {isRemote && <span className="c-own">Владелец</span>}
        </div>
        <div className="flist scroll">
          {isRemote && remoteState === "loading" && <div className="empty"><span className="spin"><L name="RefreshCw" size={20} /></span></div>}
          {isRemote && remoteState === "error" && (
            <div className="empty">
              <div style={{ color: "var(--err)", marginBottom: 10 }}>{remoteErr}</div>
              <button className="btn small" onClick={() => loadRemote(remote?.path ?? "")}>Повторить</button>
            </div>
          )}
          {isRemote && !server && <div className="empty">Добавь сервер в настройках</div>}
          {(!isRemote || remoteState === "idle") &&
            list?.entries.map((e) => {
              const isSel = sel?.side === side && sel.name === e.name;
              return (
                <div
                  key={e.name}
                  className={"frow" + (isSel ? " sel" : "")}
                  draggable
                  onDragStart={(ev) => ev.dataTransfer.setData(DND, JSON.stringify({ from: side, entry: e }))}
                  onClick={() => setSel({ side, name: e.name })}
                  onDoubleClick={() => open(side, e)}
                  onContextMenu={(ev) => {
                    ev.preventDefault();
                    setSel({ side, name: e.name });
                    setMenu({ x: ev.clientX, y: ev.clientY, side, entry: e });
                  }}
                >
                  <span className="c-name">
                    <L name={e.is_dir ? "Folder" : "FileText"} size={15} />
                    {renaming?.side === side && renaming.name === e.name ? (
                      <input
                        className="input"
                        autoFocus
                        defaultValue={e.name}
                        style={{ height: 24 }}
                        onBlur={(x) => rename(side, e.name, x.target.value)}
                        onKeyDown={(x) => {
                          if (x.key === "Enter") rename(side, e.name, (x.target as HTMLInputElement).value);
                          if (x.key === "Escape") setRenaming(null);
                        }}
                      />
                    ) : (
                      <span className="ellipsis">{e.name}</span>
                    )}
                  </span>
                  <span className="c-size dim num">{e.is_dir ? "" : fmtSize(e.size)}</span>
                  <span className="c-date dim num">{fmtDate(e.mtime)}</span>
                  {isRemote && <span className="c-perm dim mono">{e.perms}</span>}
                  {isRemote && <span className="c-own dim">{e.owner}</span>}
                </div>
              );
            })}
        </div>
      </section>
    );
  };

  const active = queue.filter((t) => t.status !== "done").length;
  return (
    <div className="appwin tool" onClick={() => setMenu(null)}>
      <TitleBar title="Файлы серверов">
        {server && (
          <div className="row" style={{ gap: 4, marginRight: 8 }}>
            <button className="btn small ghost" onClick={() => quick("df -hP / | tail -1", "Место")}><L name="HardDrive" size={14} /> Место</button>
            <button className="btn small ghost" onClick={() => api.openWindow("terminal", server)}><L name="SquareTerminal" size={14} /> Терминал</button>
          </div>
        )}
      </TitleBar>
      <div className="files-body">
        {panel("local")}
        <div className="fsplit">
          <button className="btn small icon" title="Загрузить на сервер →" disabled={sel?.side !== "local"} onClick={() => { const e = local?.entries.find((x) => x.name === sel?.name); if (e) enqueue("up", e); }}>
            <L name="ChevronRight" size={16} />
          </button>
          <button className="btn small icon" title="← Скачать" disabled={sel?.side !== "remote"} onClick={() => { const e = remote?.entries.find((x) => x.name === sel?.name); if (e) enqueue("down", e); }}>
            <L name="ChevronLeft" size={16} />
          </button>
        </div>
        {panel("remote")}
      </div>
      <div className="queue">
        <div className="row" style={{ padding: "6px 12px" }}>
          <span className="label">Очередь передач{active ? ` · ${active}` : ""}</span>
          <span className="spacer" />
          {queue.some((t) => t.status === "done" || t.status === "error") && (
            <button className="btn small ghost" onClick={() => setQueue((q) => q.filter((t) => t.status === "wait" || t.status === "run"))}>Очистить готовые</button>
          )}
        </div>
        <div className="queue-list scroll">
          {queue.length === 0 && <div className="dim" style={{ padding: "4px 12px", fontSize: 12.5 }}>Перетащи файл из одной панели в другую — он встанет в очередь.</div>}
          {queue.map((t) => {
            const p = t.total > 0 ? Math.min(100, (t.done / t.total) * 100) : t.status === "done" ? 100 : 0;
            const eta = t.speed > 0 && t.total > t.done ? Math.round((t.total - t.done) / t.speed) : 0;
            return (
              <div key={t.id} className="qrow">
                <L name={t.kind === "down" ? "Download" : "Upload"} size={14} />
                <span className="ellipsis" style={{ width: 220 }}>{t.name}</span>
                <div className="qbar"><div style={{ width: `${p}%` }} className={t.status} /></div>
                <span className="dim num" style={{ width: 210, fontSize: 12 }}>
                  {t.status === "wait" && "ждёт"}
                  {t.status === "run" && `${fmtSize(t.done)} из ${fmtSize(t.total)} · ${fmtSize(t.speed)}/с${eta ? ` · ещё ${eta} с` : ""}`}
                  {t.status === "done" && "готово"}
                  {t.status === "error" && <span style={{ color: "var(--err)" }} title={t.error}>ошибка: {t.error?.slice(0, 40)}</span>}
                </span>
              </div>
            );
          })}
        </div>
      </div>
      <AnimatePresence>
        {menu && (
          <motion.div className="ctx glass" style={{ left: menu.x, top: menu.y }} initial={{ opacity: 0, scale: 0.95 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.1 }}>
            <button onClick={() => open(menu.side, menu.entry)}>
              <L name={menu.entry.is_dir ? "FolderOpen" : menu.side === "remote" ? "Pencil" : "ExternalLink"} size={14} />
              {menu.entry.is_dir ? "Открыть" : menu.side === "remote" ? `Править (${serverName})` : "Открыть"}
            </button>
            <button onClick={() => enqueue(menu.side === "remote" ? "down" : "up", menu.entry)}>
              <L name={menu.side === "remote" ? "Download" : "Upload"} size={14} />
              {menu.side === "remote" ? "Скачать" : "Загрузить на сервер"}
            </button>
            <button onClick={() => setRenaming({ side: menu.side, name: menu.entry.name })}><L name="Type" size={14} /> Переименовать</button>
            {menu.side === "remote" && <button onClick={() => chmod(menu.entry)}><L name="Key" size={14} /> Права…</button>}
            <button className="danger" onClick={() => remove(menu.side, menu.entry)}><L name="Trash2" size={14} /> Удалить</button>
          </motion.div>
        )}
      </AnimatePresence>
      {confirm.node}
      <HostKeyDialog />
    </div>
  );
}
