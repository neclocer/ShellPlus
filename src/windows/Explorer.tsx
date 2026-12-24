// Свой проводник ShellPlus для дисков компьютера: вкладки, назад/вперёд, адресная строка,
// быстрые места, список и плитки с превью, поиск, копирование/перенос/переименование,
// удаление только в Корзину. Обычный проводник Windows не трогается.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { L } from "../components/Icon";
import { TitleBar, toast } from "../components/ui";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { fmtDate, fmtSize } from "../lib/servers";
import { startStore } from "../lib/store";
import { uid } from "../lib/util";
import "./tools.css";
import "./explorer.css";

interface Entry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  mtime: number;
  ext: string;
  hidden: boolean;
}
interface Listing {
  path: string;
  parent: string | null;
  entries: Entry[];
  free: [number, number] | null;
}
interface Places {
  places: { id: string; label: string; icon: string; path: string }[];
  drives: { path: string; label: string; free: number; total: number }[];
}
interface Tab {
  id: string;
  path: string;
  back: string[];
  fwd: string[];
}
type View = "list" | "grid";
type SortKey = "name" | "mtime" | "size" | "ext";

const IMG = new Set(["png", "jpg", "jpeg", "gif", "bmp", "webp"]);
const DND = "application/x-shellplus-paths";
const LS = "shellplus.explorer";

function loadPrefs(): { view: View; hidden: boolean; sort: SortKey; desc: boolean } {
  try {
    return { view: "list", hidden: false, sort: "name", desc: false, ...JSON.parse(localStorage.getItem(LS) || "{}") };
  } catch {
    return { view: "list", hidden: false, sort: "name", desc: false };
  }
}

function crumbs(path: string): { label: string; path: string }[] {
  const win = path.includes("\\");
  const sep = win ? "\\" : "/";
  const parts = path.split(/[\\/]/).filter(Boolean);
  const out: { label: string; path: string }[] = [];
  let acc = win ? "" : "/";
  parts.forEach((p, i) => {
    acc = win ? (i === 0 ? p + sep : acc + (acc.endsWith(sep) ? "" : sep) + p) : acc + (acc.endsWith("/") ? "" : "/") + p;
    out.push({ label: p, path: acc });
  });
  if (!win) out.unshift({ label: "/", path: "/" });
  return out;
}

const kindOf = (e: Entry) => (e.is_dir ? "Папка" : e.ext ? e.ext.toUpperCase() + "-файл" : "Файл");

export default function Explorer() {
  const [tabs, setTabs] = useState<Tab[]>([{ id: uid(), path: "", back: [], fwd: [] }]);
  const [active, setActive] = useState(0);
  const tab = tabs[Math.min(active, tabs.length - 1)];
  const [list, setList] = useState<Listing | null>(null);
  const [err, setErr] = useState("");
  const [places, setPlaces] = useState<Places | null>(null);
  const [prefs, setPrefs] = useState(loadPrefs);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [anchor, setAnchor] = useState<string | null>(null);
  const [editAddr, setEditAddr] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<Entry[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; entry: Entry | null } | null>(null);
  const [clip, setClip] = useState<{ op: "copy" | "move"; paths: string[] } | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const mainRef = useRef<HTMLDivElement>(null);
  const addTabRef = useRef<(p: string) => void>(() => {});

  useEffect(() => localStorage.setItem(LS, JSON.stringify(prefs)), [prefs]);

  const load = useCallback(
    async (path: string) => {
      try {
        const l = await invoke<Listing>("fs_list", { path, hidden: prefs.hidden });
        setList(l);
        setErr("");
        return l;
      } catch (e) {
        setErr(String(e));
        return null;
      }
    },
    [prefs.hidden],
  );

  const setTab = (fn: (t: Tab) => Tab) => setTabs((ts) => ts.map((t, i) => (i === active ? fn(t) : t)));
  const go = async (path: string, push = true) => {
    const l = await load(path);
    if (!l) return;
    setSel(new Set());
    setQuery("");
    setFound(null);
    setTab((t) => ({ ...t, path: l.path, back: push && t.path && t.path !== l.path ? [...t.back, t.path] : t.back, fwd: push ? [] : t.fwd }));
  };
  const back = () => {
    const p = tab.back[tab.back.length - 1];
    if (!p) return;
    load(p).then((l) => l && setTab((t) => ({ ...t, path: l.path, back: t.back.slice(0, -1), fwd: [t.path, ...t.fwd] })));
  };
  const fwd = () => {
    const p = tab.fwd[0];
    if (!p) return;
    load(p).then((l) => l && setTab((t) => ({ ...t, path: l.path, back: [...t.back, t.path], fwd: t.fwd.slice(1) })));
  };
  const up = () => list?.parent && go(list.parent);
  const refresh = () =>
    load(tab.path).then(() => {
      if (query) runSearch(query);
    });

  useEffect(() => {
    startStore().then(async () => {
      api.windowReady();
      invoke<Places>("fs_places").then(setPlaces).catch(() => {});
      const p = await api.takePending();
      go(p || "");
    });
    const un = on<string>("tool://arg", (p) => addTabRef.current(p));
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Смена вкладки или «скрытых файлов» — перечитать.
  useEffect(() => {
    if (tab.path !== undefined) load(tab.path);
    setSel(new Set());
    setFound(null);
    setQuery("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, prefs.hidden]);

  // Файлы, брошенные из другой программы, копируются сюда (или в папку под курсором).
  useEffect(() => {
    if (!inTauri) return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type !== "drop" || !list) return;
      const dpr = window.devicePixelRatio || 1;
      const el = document.elementFromPoint(e.payload.position.x / dpr, e.payload.position.y / dpr)?.closest<HTMLElement>("[data-dir]");
      const dest = el?.dataset.dir || list.path;
      fileOp("copy", e.payload.paths, dest);
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [list?.path]);

  const runSearch = async (q: string) => {
    if (!q.trim() || !list) return setFound(null);
    setSearching(true);
    try {
      setFound(await invoke<Entry[]>("fs_search", { dir: list.path, query: q, hidden: prefs.hidden }));
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setSearching(false);
    }
  };

  const entries = useMemo(() => {
    const src = found ?? list?.entries ?? [];
    const k = prefs.sort;
    const m = prefs.desc ? -1 : 1;
    return [...src].sort((a, b) => {
      if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
      const v = k === "name" ? a.name.localeCompare(b.name, "ru", { numeric: true }) : k === "ext" ? a.ext.localeCompare(b.ext) : (a[k] as number) - (b[k] as number);
      return v * m || a.name.localeCompare(b.name);
    });
  }, [found, list, prefs.sort, prefs.desc]);

  const selected = entries.filter((e) => sel.has(e.path));
  const open = (e: Entry) => (e.is_dir ? go(e.path) : invoke("fs_open", { path: e.path }).catch((x) => toast(String(x), "err")));

  async function fileOp(op: "copy" | "move" | "trash", paths: string[], dest?: string) {
    if (!paths.length) return;
    if (dest && paths.some((p) => dest === p || dest.startsWith(p + "\\") || dest.startsWith(p + "/"))) return toast("Нельзя положить папку саму в себя", "err");
    try {
      await invoke("fs_op", { op, paths, dest: dest ?? null });
      if (op === "trash") toast(`В Корзине: ${paths.length} шт.`);
    } catch (e) {
      toast(String(e), "err");
    }
    refresh();
  }

  const clickItem = (e: Entry, ev: React.MouseEvent) => {
    setMenu(null);
    if (ev.shiftKey && anchor) {
      const a = entries.findIndex((x) => x.path === anchor);
      const b = entries.findIndex((x) => x.path === e.path);
      const [s, t] = a < b ? [a, b] : [b, a];
      setSel(new Set(entries.slice(s, t + 1).map((x) => x.path)));
    } else if (ev.ctrlKey || ev.metaKey) {
      const n = new Set(sel);
      if (n.has(e.path)) n.delete(e.path);
      else n.add(e.path);
      setSel(n);
      setAnchor(e.path);
    } else {
      setSel(new Set([e.path]));
      setAnchor(e.path);
    }
  };

  const newFolder = async () => {
    if (!list) return;
    try {
      const p = await invoke<string>("fs_mkdir", { dir: list.path, name: null });
      await load(list.path);
      setSel(new Set([p]));
      setRenaming(p);
    } catch (e) {
      toast(String(e), "err");
    }
  };
  const rename = async (e: Entry, name: string) => {
    setRenaming(null);
    if (!name || name === e.name) return;
    try {
      const p = await invoke<string>("fs_rename", { path: e.path, name });
      await refresh();
      setSel(new Set([p]));
    } catch (x) {
      toast(String(x), "err");
    }
  };
  const paste = () => {
    if (!clip || !list) return;
    fileOp(clip.op, clip.paths, list.path);
    if (clip.op === "move") setClip(null);
  };

  // Клавиатура.
  useEffect(() => {
    const k = (ev: KeyboardEvent) => {
      const t = ev.target as HTMLElement;
      if (t.tagName === "INPUT" || t.tagName === "TEXTAREA") return;
      const paths = [...sel];
      if (ev.key === "Enter" && selected.length === 1) open(selected[0]);
      else if (ev.key === "Backspace" || (ev.altKey && ev.key === "ArrowUp")) up();
      else if (ev.altKey && ev.key === "ArrowLeft") back();
      else if (ev.altKey && ev.key === "ArrowRight") fwd();
      else if (ev.key === "Delete" && paths.length) fileOp("trash", paths);
      else if (ev.key === "F2" && selected.length === 1) setRenaming(selected[0].path);
      else if (ev.key === "F5") refresh();
      else if (ev.ctrlKey && ev.key.toLowerCase() === "a") (ev.preventDefault(), setSel(new Set(entries.map((e) => e.path))));
      else if (ev.ctrlKey && ev.key.toLowerCase() === "c" && paths.length) setClip({ op: "copy", paths });
      else if (ev.ctrlKey && ev.key.toLowerCase() === "x" && paths.length) setClip({ op: "move", paths });
      else if (ev.ctrlKey && ev.key.toLowerCase() === "v") paste();
      else if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "n") (ev.preventDefault(), newFolder());
      else if (ev.ctrlKey && ev.key.toLowerCase() === "t") (ev.preventDefault(), addTab(tab.path));
      else if (ev.ctrlKey && ev.key.toLowerCase() === "w" && tabs.length > 1) (ev.preventDefault(), closeTab(active));
      else if (ev.key === "Escape") (setMenu(null), setSel(new Set()));
      else return;
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const addTab = (path: string) => {
    setActive(tabs.length);
    setTabs((ts) => [...ts, { id: uid(), path, back: [], fwd: [] }]);
  };
  addTabRef.current = addTab;
  const closeTab = (i: number) => {
    setTabs((ts) => ts.filter((_, j) => j !== i));
    setActive((a) => (a >= i && a > 0 ? a - 1 : a));
  };

  // Перетаскивание внутри проводника: на папку или место слева — перенос, с Ctrl — копия.
  const dragStart = (e: Entry, ev: React.DragEvent) => {
    const paths = sel.has(e.path) ? [...sel] : [e.path];
    if (!sel.has(e.path)) setSel(new Set([e.path]));
    ev.dataTransfer.setData(DND, JSON.stringify(paths));
    ev.dataTransfer.effectAllowed = "copyMove";
  };
  const dropProps = (dir: string) => ({
    "data-dir": dir,
    onDragOver: (ev: React.DragEvent) => {
      if (!ev.dataTransfer.types.includes(DND)) return;
      ev.preventDefault();
      ev.dataTransfer.dropEffect = ev.ctrlKey ? "copy" : "move";
      setDropTarget(dir);
    },
    onDragLeave: () => setDropTarget((d) => (d === dir ? null : d)),
    onDrop: (ev: React.DragEvent) => {
      const raw = ev.dataTransfer.getData(DND);
      setDropTarget(null);
      if (!raw) return;
      ev.preventDefault();
      ev.stopPropagation();
      fileOp(ev.ctrlKey ? "copy" : "move", JSON.parse(raw), dir);
    },
  });

  const sortBy = (k: SortKey) => setPrefs((p) => ({ ...p, sort: k, desc: p.sort === k ? !p.desc : false }));
  const selSize = selected.reduce((n, e) => n + e.size, 0);
  const title = list ? list.path.split(/[\\/]/).filter(Boolean).pop() || list.path : "Проводник";

  return (
    <div className="tool explorer" onClick={() => setMenu(null)}>
      <TitleBar title={<span className="row" style={{ gap: 8 }}><L name="FolderOpen" size={15} /> Проводник</span>}>
        <div className="tabs-strip">
          {tabs.map((t, i) => (
            <div key={t.id} className={"ttab" + (i === active ? " on" : "")} onClick={() => setActive(i)} onAuxClick={(e) => e.button === 1 && tabs.length > 1 && closeTab(i)}>
              <L name="Folder" size={13} />
              <span className="ellipsis">{i === active ? title : t.path.split(/[\\/]/).filter(Boolean).pop() || t.path || "Дом"}</span>
              {tabs.length > 1 && (
                <button className="x" onClick={(e) => (e.stopPropagation(), closeTab(i))}>
                  <L name="X" size={12} />
                </button>
              )}
            </div>
          ))}
          <button className="ttab add" title="Новая вкладка (Ctrl+T)" onClick={() => addTab(tab.path)}>
            <L name="Plus" size={14} />
          </button>
        </div>
      </TitleBar>
      <div className="ex-toolbar">
        <button className="ibtn" disabled={!tab.back.length} onClick={back} title="Назад (Alt+←)"><L name="ArrowLeft" size={16} /></button>
        <button className="ibtn" disabled={!tab.fwd.length} onClick={fwd} title="Вперёд (Alt+→)"><L name="ArrowRight" size={16} /></button>
        <button className="ibtn" disabled={!list?.parent} onClick={up} title="Вверх (Backspace)"><L name="ArrowUp" size={16} /></button>
        <button className="ibtn" onClick={refresh} title="Обновить (F5)"><L name="RotateCw" size={15} /></button>
        <div className="ex-addr" onClick={() => editAddr === null && setEditAddr(list?.path ?? "")}>
          {editAddr !== null ? (
            <input
              className="input mono"
              autoFocus
              value={editAddr}
              onChange={(e) => setEditAddr(e.target.value)}
              onBlur={() => setEditAddr(null)}
              onKeyDown={(e) => {
                if (e.key === "Enter") (go(editAddr.trim()), setEditAddr(null));
                if (e.key === "Escape") setEditAddr(null);
              }}
            />
          ) : (
            crumbs(list?.path ?? "").map((c, i, a) => (
              <span key={c.path} className="crumb-wrap">
                <button className="crumb" {...dropProps(c.path)} onClick={(e) => (e.stopPropagation(), go(c.path))}>{c.label}</button>
                {i < a.length - 1 && <L name="ChevronRight" size={13} />}
              </span>
            ))
          )}
        </div>
        <div className="ex-search">
          <L name="Search" size={14} />
          <input
            className="input"
            placeholder="Поиск в этой папке"
            value={query}
            onChange={(e) => (setQuery(e.target.value), !e.target.value && setFound(null))}
            onKeyDown={(e) => e.key === "Enter" && runSearch(query)}
          />
          {searching && <span className="spin" style={{ display: "inline-flex" }}><L name="Loader2" size={14} /></span>}
        </div>
        <div className="seg">
          <button className={prefs.view === "list" ? "on" : ""} onClick={() => setPrefs((p) => ({ ...p, view: "list" }))} title="Список"><L name="List" size={15} /></button>
          <button className={prefs.view === "grid" ? "on" : ""} onClick={() => setPrefs((p) => ({ ...p, view: "grid" }))} title="Плитки"><L name="LayoutGrid" size={15} /></button>
        </div>
      </div>
      <div className="tool-body">
        <aside className="tool-side scroll">
          <div className="label dim">Места</div>
          {places?.places.map((p) => (
            <button key={p.id} className={"side-item" + (dropTarget === p.path ? " drop" : "") + (list?.path === p.path ? " on" : "")} onClick={() => go(p.path)} {...dropProps(p.path)}>
              <L name={p.icon} size={15} /> {p.label}
            </button>
          ))}
          <div className="label dim" style={{ marginTop: 12 }}>Диски</div>
          {places?.drives.map((d) => (
            <button key={d.path} className={"side-item drive" + (dropTarget === d.path ? " drop" : "")} onClick={() => go(d.path)} {...dropProps(d.path)}>
              <L name="HardDrive" size={15} />
              <span className="drive-text">
                <span>{d.label} ({d.path.replace(/\\$/, "")})</span>
                {d.total > 0 && (
                  <span className="drive-bar"><i style={{ width: `${100 - (d.free / d.total) * 100}%` }} /></span>
                )}
              </span>
            </button>
          ))}
          <div style={{ flex: 1 }} />
          <label className="side-check">
            <input type="checkbox" checked={prefs.hidden} onChange={(e) => setPrefs((p) => ({ ...p, hidden: e.target.checked }))} /> Скрытые файлы
          </label>
        </aside>
        <div
          ref={mainRef}
          className={"ex-main scroll" + (prefs.view === "grid" ? " grid" : "")}
          onClick={(e) => e.target === e.currentTarget && setSel(new Set())}
          onContextMenu={(e) => {
            if (e.target !== e.currentTarget) return;
            e.preventDefault();
            setMenu({ x: e.clientX, y: e.clientY, entry: null });
          }}
        >
          {err && <div className="ex-empty"><L name="TriangleAlert" size={22} />{err}</div>}
          {!err && entries.length === 0 && <div className="ex-empty dim">{found ? "Ничего не нашлось" : "Папка пуста"}</div>}
          {prefs.view === "list" && entries.length > 0 && (
            <div className="ex-head">
              {(["name", "mtime", "ext", "size"] as SortKey[]).map((k) => (
                <button key={k} className={"col-" + k} onClick={() => sortBy(k)}>
                  {{ name: "Имя", mtime: "Изменён", ext: "Тип", size: "Размер" }[k]}
                  {prefs.sort === k && <L name={prefs.desc ? "ChevronDown" : "ChevronUp"} size={12} />}
                </button>
              ))}
            </div>
          )}
          {entries.map((e) => (
            <div
              key={e.path}
              className={"ex-item" + (sel.has(e.path) ? " sel" : "") + (clip?.op === "move" && clip.paths.includes(e.path) ? " cut" : "") + (dropTarget === e.path ? " drop" : "") + (e.hidden ? " hid" : "")}
              draggable
              onDragStart={(ev) => dragStart(e, ev)}
              {...(e.is_dir ? dropProps(e.path) : {})}
              onClick={(ev) => (ev.stopPropagation(), clickItem(e, ev))}
              onDoubleClick={() => open(e)}
              onContextMenu={(ev) => {
                ev.preventDefault();
                ev.stopPropagation();
                if (!sel.has(e.path)) setSel(new Set([e.path]));
                setMenu({ x: ev.clientX, y: ev.clientY, entry: e });
              }}
              title={found ? e.path : undefined}
            >
              <FileIcon e={e} big={prefs.view === "grid"} />
              {renaming === e.path ? (
                <input
                  className="input ex-rename"
                  autoFocus
                  defaultValue={e.name}
                  onClick={(ev) => ev.stopPropagation()}
                  onFocus={(ev) => {
                    const dot = e.is_dir ? -1 : e.name.lastIndexOf(".");
                    ev.target.setSelectionRange(0, dot > 0 ? dot : e.name.length);
                  }}
                  onBlur={(ev) => rename(e, ev.target.value.trim())}
                  onKeyDown={(ev) => {
                    if (ev.key === "Enter") (ev.target as HTMLInputElement).blur();
                    if (ev.key === "Escape") setRenaming(null);
                  }}
                />
              ) : (
                <span className="ex-name">{e.name}</span>
              )}
              {prefs.view === "list" && (
                <>
                  <span className="col-mtime dim">{e.mtime ? fmtDate(e.mtime) : ""}</span>
                  <span className="col-ext dim">{kindOf(e)}</span>
                  <span className="col-size dim">{e.is_dir ? "" : fmtSize(e.size)}</span>
                </>
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="ex-status dim">
        <span>{found ? `Найдено: ${found.length}` : `Объектов: ${entries.length}`}</span>
        {selected.length > 0 && <span>Выбрано: {selected.length}{selSize ? `, ${fmtSize(selSize)}` : ""}</span>}
        {clip && <span>{clip.op === "copy" ? "Скопировано" : "Вырезано"}: {clip.paths.length} — Ctrl+V, чтобы вставить</span>}
        <span style={{ flex: 1 }} />
        {list?.free && <span>Свободно {fmtSize(list.free[0])} из {fmtSize(list.free[1])}</span>}
      </div>
      <AnimatePresence>
        {menu && (
          <motion.div
            className="ex-menu glass"
            style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 320) }}
            initial={{ opacity: 0, scale: 0.96 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0 }}
            onClick={(e) => e.stopPropagation()}
          >
            {menu.entry ? (
              <>
                <MItem icon="ExternalLink" label="Открыть" onClick={() => (open(menu.entry!), setMenu(null))} />
                {menu.entry.is_dir && <MItem icon="PanelTop" label="Открыть в новой вкладке" onClick={() => (addTab(menu.entry!.path), setMenu(null))} />}
                <MItem icon="FolderSearch" label="Показать в проводнике Windows" onClick={() => (invoke("fs_reveal", { path: menu.entry!.path }), setMenu(null))} />
                <div className="sep" />
                <MItem icon="Copy" label="Копировать" hint="Ctrl+C" onClick={() => (setClip({ op: "copy", paths: [...sel] }), setMenu(null))} />
                <MItem icon="Scissors" label="Вырезать" hint="Ctrl+X" onClick={() => (setClip({ op: "move", paths: [...sel] }), setMenu(null))} />
                {menu.entry.is_dir && clip && <MItem icon="ClipboardPaste" label="Вставить в эту папку" onClick={() => (fileOp(clip.op, clip.paths, menu.entry!.path), setMenu(null))} />}
                <MItem icon="Link" label="Копировать путь" onClick={() => (navigator.clipboard.writeText(selected.map((s) => s.path).join("\n") || menu.entry!.path), setMenu(null))} />
                <div className="sep" />
                <MItem icon="PencilLine" label="Переименовать" hint="F2" onClick={() => (setRenaming(menu.entry!.path), setMenu(null))} />
                <MItem icon="Trash2" label="В Корзину" hint="Del" danger onClick={() => (fileOp("trash", [...sel]), setMenu(null))} />
              </>
            ) : (
              <>
                <MItem icon="FolderPlus" label="Новая папка" hint="Ctrl+Shift+N" onClick={() => (newFolder(), setMenu(null))} />
                {clip && <MItem icon="ClipboardPaste" label="Вставить" hint="Ctrl+V" onClick={() => (paste(), setMenu(null))} />}
                <MItem icon="RotateCw" label="Обновить" hint="F5" onClick={() => (refresh(), setMenu(null))} />
                <div className="sep" />
                <MItem icon="FolderSearch" label="Открыть в проводнике Windows" onClick={() => (list && invoke("fs_reveal", { path: list.path }), setMenu(null))} />
              </>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function MItem({ icon, label, hint, danger, onClick }: { icon: string; label: string; hint?: string; danger?: boolean; onClick: () => void }) {
  return (
    <button className={danger ? "danger" : ""} onClick={onClick}>
      <L name={icon} size={14} />
      <span style={{ flex: 1 }}>{label}</span>
      {hint && <span className="dim hint">{hint}</span>}
    </button>
  );
}

// Иконки по расширению берём у Windows один раз на тип, превью картинок — из ядра с кэшем.
const iconCache = new Map<string, Promise<string | null>>();
function fileIcon(e: Entry): Promise<string | null> {
  const key = e.is_dir ? "<dir>" : ["exe", "lnk", "ico", "url", "msi"].includes(e.ext) ? e.path : "." + e.ext;
  let p = iconCache.get(key);
  if (!p) {
    p = inTauri ? invoke<string | null>("fs_icon", { path: e.path }).catch(() => null) : Promise.resolve(null);
    iconCache.set(key, p);
  }
  return p;
}

function FileIcon({ e, big }: { e: Entry; big: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [icon, setIcon] = useState<string | null>(null);
  const [thumb, setThumb] = useState<string | null>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver((xs) => xs.some((x) => x.isIntersecting) && (setSeen(true), io.disconnect()), { rootMargin: "200px" });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  useEffect(() => {
    if (!seen) return;
    let alive = true;
    let url: string | null = null;
    fileIcon(e).then((i) => alive && setIcon(i));
    if (big && IMG.has(e.ext) && inTauri) {
      invoke<ArrayBuffer>("fs_thumb", { path: e.path, size: 192 })
        .then((b) => {
          if (!alive) return;
          url = URL.createObjectURL(new Blob([b], { type: "image/png" }));
          setThumb(url);
        })
        .catch(() => {});
    }
    return () => {
      alive = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [seen, e.path, e.ext, e.is_dir, big]);
  return (
    <div ref={ref} className={"ex-icon" + (thumb ? " thumb" : "")}>
      {thumb ? <img src={thumb} alt="" draggable={false} /> : icon ? <img src={icon} alt="" draggable={false} /> : <L name={e.is_dir ? "Folder" : "File"} size={big ? 40 : 18} />}
    </div>
  );
}
