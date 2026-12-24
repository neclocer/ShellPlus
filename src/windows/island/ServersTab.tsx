// Вкладка «Серверы» острова: состояние серверов и быстрые кнопки.
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { api } from "../../lib/ipc";
import { srv } from "../../lib/servers";
import { useApp } from "../../lib/store";

type Status = Awaited<ReturnType<typeof srv.status>>;

export default function ServersTab() {
  const servers = useApp((s) => s.config?.servers.list ?? []);
  const snippets = useApp((s) => s.config?.servers.snippets ?? []);
  const [st, setSt] = useState<Record<string, Status | "loading">>({});
  useEffect(() => {
    servers.forEach((s) => {
      setSt((m) => ({ ...m, [s.id]: "loading" }));
      srv
        .status(s.id)
        .then((r) => setSt((m) => ({ ...m, [s.id]: r })))
        .catch(() => setSt((m) => ({ ...m, [s.id]: { id: s.id, online: false, latency_ms: 0, disk: null } })));
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [servers.length]);
  if (servers.length === 0)
    return (
      <div className="empty" style={{ paddingTop: 70 }}>
        <L name="Server" size={34} />
        <div style={{ margin: "8px 0 12px" }}>Серверов пока нет</div>
        <button className="btn" onClick={() => api.openWindow("settings", "servers")}>Добавить сервер</button>
      </div>
    );
  return (
    <div className="col" style={{ gap: 8, height: "100%", overflowY: "auto" }}>
      {servers.map((s) => {
        const x = st[s.id];
        const ok = x && x !== "loading" && x.online;
        return (
          <div key={s.id} className="tile row" style={{ padding: "10px 12px", gap: 12 }}>
            <span className={"st " + (x === "loading" ? "connecting" : ok ? "open" : "error")} />
            <div className="grow">
              <div style={{ fontWeight: 600 }}>{s.name}</div>
              <div className="dim" style={{ fontSize: 12 }}>
                {x === "loading" || !x ? "проверяю…" : ok ? `${x.latency_ms} мс${x.disk ? ` · свободно ${x.disk.free} из ${x.disk.size}` : ""}` : "не отвечает"}
              </div>
            </div>
            <button className="btn small" onClick={() => api.openWindow("terminal", s.id)}><L name="SquareTerminal" size={14} /> Терминал</button>
            <button className="btn small" onClick={() => api.openWindow("files", s.id)}><L name="FolderTree" size={14} /> Файлы</button>
          </div>
        );
      })}
      {snippets.length > 0 && (
        <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
          {snippets.map((sn) => (
            <button
              key={sn.id}
              className="chip"
              title={sn.command}
              onClick={() => {
                const target = sn.server || servers[0]?.id;
                if (!target) return;
                const card = (kind: string, title: string, body: string) => window.dispatchEvent(new CustomEvent("island-card", { detail: { kind, title, body } }));
                srv.exec(target, sn.command).then((r) => card("server", sn.name || "Готово", r.out.trim().slice(0, 200))).catch((e) => card("error", "Команда не выполнена", String(e)));
              }}
            >
              <L name="Zap" size={13} /> {sn.name || sn.command}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
