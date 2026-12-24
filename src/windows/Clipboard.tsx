// История буфера обмена: всплывает у курсора по Alt+V. Enter — вставить, ↑↓ — выбор.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useRef, useState } from "react";
import { L } from "../components/Icon";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore } from "../lib/store";
import "./clipboard.css";

export interface ClipItem {
  id: string;
  kind: "text" | "image" | "files";
  text: string;
  files: string[];
  thumb: string;
  ts: number;
  pinned: boolean;
}

export const clip = {
  list: (query = "") => invoke<ClipItem[]>("clip_list", { query }),
  use: (id: string, paste: boolean) => invoke<void>("clip_use", { id, paste }),
  edit: (id: string, op: "pin" | "delete" | "clear") => invoke<void>("clip_edit", { id, op }),
};

export function ago(ts: number) {
  const s = Math.max(0, (Date.now() - ts) / 1000);
  if (s < 60) return "только что";
  if (s < 3600) return `${Math.floor(s / 60)} мин назад`;
  if (s < 86400) return `${Math.floor(s / 3600)} ч назад`;
  return new Date(ts).toLocaleDateString("ru-RU", { day: "numeric", month: "short" });
}

export function ClipRow({ it, active, onUse, onPin, onDelete }: { it: ClipItem; active?: boolean; onUse: () => void; onPin: () => void; onDelete: () => void }) {
  return (
    <div className={"clip-row" + (active ? " on" : "")} onClick={onUse}>
      <div className="clip-ic">
        <L name={it.kind === "image" ? "Image" : it.kind === "files" ? "Files" : "Type"} size={15} />
      </div>
      <div className="grow" style={{ minWidth: 0 }}>
        {it.kind === "image" ? (
          <img className="clip-thumb" src={it.thumb} alt="" />
        ) : it.kind === "files" ? (
          <div className="clip-text">{it.files.map((f) => f.split(/[\\/]/).pop()).join(", ")}</div>
        ) : (
          <div className="clip-text">{it.text}</div>
        )}
        <div className="clip-meta">{ago(it.ts)}{it.kind === "image" ? ` · ${it.text}` : ""}</div>
      </div>
      <div className="clip-tools" onClick={(e) => e.stopPropagation()}>
        <button className={it.pinned ? "on" : ""} title={it.pinned ? "Открепить" : "Закрепить"} onClick={onPin}>
          <L name="Pin" size={14} />
        </button>
        <button title="Удалить" onClick={onDelete}>
          <L name="X" size={14} />
        </button>
      </div>
    </div>
  );
}

export default function ClipboardPopup() {
  const [items, setItems] = useState<ClipItem[]>([]);
  const [q, setQ] = useState("");
  const [idx, setIdx] = useState(0);
  const [open, setOpen] = useState(true);
  const input = useRef<HTMLInputElement>(null);
  const qRef = useRef(q);
  qRef.current = q;

  const reload = () => clip.list(qRef.current).then((l) => setItems(l ?? []));
  useEffect(() => {
    startStore().then(() => api.windowReady());
    reload();
    const un = [
      on("clip://changed", reload),
      on("clipboard://open", () => {
        setQ("");
        setIdx(0);
        setOpen(true);
        clip.list("").then((l) => setItems(l ?? []));
        setTimeout(() => input.current?.focus(), 30);
      }),
    ];
    const hide = () => {
      setOpen(false);
      if (inTauri) setTimeout(() => getCurrentWindow().hide(), 120);
    };
    window.addEventListener("blur", hide);
    return () => {
      un.forEach((p) => p.then((f) => f()));
      window.removeEventListener("blur", hide);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    reload();
    setIdx(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);

  const use = (it: ClipItem, paste = true) => clip.use(it.id, paste).catch(() => {});
  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="clip-pop glass"
          initial={{ opacity: 0, scale: 0.96, y: -8 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.97 }}
          transition={{ type: "spring", stiffness: 500, damping: 34 }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") (e.preventDefault(), setIdx((i) => Math.min(items.length - 1, i + 1)));
            if (e.key === "ArrowUp") (e.preventDefault(), setIdx((i) => Math.max(0, i - 1)));
            if (e.key === "Enter" && items[idx]) use(items[idx], !e.ctrlKey);
            if (e.key === "Escape") inTauri && getCurrentWindow().hide();
          }}
        >
          <div className="row" style={{ padding: 10, gap: 8 }}>
            <L name="Search" size={16} />
            <input ref={input} className="clip-search" autoFocus placeholder="Поиск в истории буфера" value={q} onChange={(e) => setQ(e.target.value)} />
            <button className="btn small ghost" title="Очистить (кроме закреплённых)" onClick={() => clip.edit("", "clear")}>
              <L name="Trash2" size={14} />
            </button>
          </div>
          <div className="clip-list scroll">
            {items.length === 0 && <div className="empty">История пуста. Скопируй что-нибудь — оно появится здесь.</div>}
            {items.map((it, i) => (
              <ClipRow key={it.id} it={it} active={i === idx} onUse={() => use(it)} onPin={() => clip.edit(it.id, "pin")} onDelete={() => clip.edit(it.id, "delete")} />
            ))}
          </div>
          <div className="clip-foot dim">Enter — вставить · Ctrl+Enter — только скопировать · Esc — закрыть</div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
