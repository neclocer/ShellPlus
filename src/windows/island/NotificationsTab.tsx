import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { inTauri, invoke, on } from "../../lib/ipc";
import { useApp } from "../../lib/store";
import type { Note } from "../../lib/types";

const ICONS: Record<string, string> = {
  timer: "AlarmClock",
  error: "TriangleAlert",
  server: "Server",
  screenshot: "Camera",
  upload: "Upload",
  clipboard: "Clipboard",
  profile: "Layers",
  color: "Pipette",
  mic: "Mic",
  os: "MessageSquare",
  telegram: "Send",
};

const demo: Note[] = [
  { id: 3, kind: "profile", title: "Профиль «Музыка»", body: "Включён", icon: "Music", at: Date.now() - 60_000, read: false },
  { id: 2, kind: "timer", title: "Помодоро: время вышло", body: "Таймер закончился", at: Date.now() - 3_600_000, read: true },
  { id: 1, kind: "server", title: "prod", body: "deploy ok", at: Date.now() - 86_400_000 * 1.2, read: true },
];

function dayLabel(t: number) {
  const d = new Date(t);
  const today = new Date();
  const y = new Date(Date.now() - 86_400_000);
  if (d.toDateString() === today.toDateString()) return "Сегодня";
  if (d.toDateString() === y.toDateString()) return "Вчера";
  return d.toLocaleDateString("ru-RU", { day: "numeric", month: "long" });
}

export function NotificationsTab() {
  const [list, setList] = useState<Note[]>(inTauri ? [] : demo);
  const dnd = useApp((s) => !!s.config?.general.dnd);
  useEffect(() => {
    if (!inTauri) return;
    invoke<Note[]>("notif_list").then(setList);
    invoke("notif_read_all").catch(() => {});
    const a = on<Note>("notif://added", (n) => setList((l) => (l.some((x) => x.id === n.id) ? l : [n, ...l])));
    const b = on("notif://cleared", () => setList([]));
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  }, []);
  const groups: [string, Note[]][] = [];
  for (const n of list) {
    const k = dayLabel(n.at);
    const g = groups.find((x) => x[0] === k);
    if (g) g[1].push(n);
    else groups.push([k, [n]]);
  }
  return (
    <div className="notes">
      <div className="row" style={{ marginBottom: 8, gap: 8 }}>
        <button className={"chip" + (dnd ? " on" : "")} onClick={() => invoke("cc_dnd", { on: !dnd })}>
          <L name={dnd ? "BellOff" : "Bell"} size={14} /> {dnd ? "Не беспокоить включено" : "Не беспокоить"}
        </button>
        <span className="spacer" />
        {list.length > 0 && (
          <button className="btn small ghost" onClick={() => (inTauri ? invoke("notif_clear") : setList([]))}>
            <L name="Trash2" size={14} /> Очистить
          </button>
        )}
      </div>
      {list.length === 0 ? (
        <div className="empty" style={{ paddingTop: 50 }}>
          <L name="Bell" size={26} />
          <div>Уведомлений нет</div>
          <div className="dim" style={{ fontSize: 12 }}>Здесь собираются карточки острова: таймеры, серверы, скриншоты, профили</div>
        </div>
      ) : (
        <div className="notes-list scroll">
          {groups.map(([day, items]) => (
            <div key={day}>
              <div className="notes-day dim">{day}</div>
              <AnimatePresence initial={false}>
                {items.map((n) => (
                  <motion.div key={n.id} className={"note" + (n.read ? "" : " unread") + (n.kind === "error" ? " err" : "")} initial={{ opacity: 0, x: 12 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, height: 0 }}>
                    <span className="note-ic"><L name={n.icon ?? ICONS[n.kind] ?? "Bell"} size={16} /></span>
                    <div className="grow" style={{ minWidth: 0 }}>
                      <div className="ellipsis" style={{ fontWeight: 600, fontSize: 13 }}>{n.title}</div>
                      {n.body && <div className="dim note-body">{n.body}</div>}
                    </div>
                    <span className="dim num" style={{ fontSize: 11 }}>{new Date(n.at).toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" })}</span>
                    <button className="btn small ghost icon" title="Убрать" onClick={() => (setList((l) => l.filter((x) => x.id !== n.id)), invoke("notif_remove", { id: n.id }))}>
                      <L name="X" size={13} />
                    </button>
                  </motion.div>
                ))}
              </AnimatePresence>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
