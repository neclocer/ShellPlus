// Вкладка «Буфер» острова: последние записи, клик — скопировать.
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { api, on } from "../../lib/ipc";
import { clip, ClipRow, type ClipItem } from "../Clipboard";
import "../clipboard.css";

export default function ClipboardTab() {
  const [items, setItems] = useState<ClipItem[]>([]);
  const [q, setQ] = useState("");
  useEffect(() => {
    const load = () => clip.list(q).then((l) => setItems(l ?? []));
    load();
    const un = on("clip://changed", load);
    return () => {
      un.then((f) => f());
    };
  }, [q]);
  return (
    <div className="col" style={{ height: "100%", gap: 8 }}>
      <div className="row" style={{ gap: 8 }}>
        <input className="input" placeholder="Поиск" value={q} onChange={(e) => setQ(e.target.value)} />
        <button className="btn small" onClick={() => api.openWindow("clipboard")} title="Открыть окном (Alt+V)">
          <L name="ExternalLink" size={14} />
        </button>
      </div>
      <div className="scroll" style={{ flex: 1, minHeight: 0 }}>
        {items.length === 0 && <div className="empty">История пуста</div>}
        {items.slice(0, 40).map((it) => (
          <ClipRow
            key={it.id}
            it={it}
            onUse={() => clip.use(it.id, false).then(() => window.dispatchEvent(new CustomEvent("island-card", { detail: { kind: "clipboard", title: "Скопировано", body: it.kind === "text" ? it.text.slice(0, 60) : "" } })))}
            onPin={() => clip.edit(it.id, "pin")}
            onDelete={() => clip.edit(it.id, "delete")}
          />
        ))}
      </div>
    </div>
  );
}
