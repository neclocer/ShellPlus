import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { HostKeyDialog } from "../../components/HostKeyDialog";
import { L } from "../../components/Icon";
import { Seg, SettingRow, toast, useConfirm } from "../../components/ui";
import { api, inTauri } from "../../lib/ipc";
import { srv, withHostKey } from "../../lib/servers";
import type { ServerEntry, Snippet } from "../../lib/types";
import { uid } from "../../lib/util";
import { ColorRow } from "../editor/Inspector";
import { Head, useSection } from "./sections";

function ServerForm({ s, onChange, onDelete }: { s: ServerEntry; onChange: (s: ServerEntry) => void; onDelete: () => void }) {
  const [secret, setSecret] = useState("");
  const [has, setHas] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  useEffect(() => {
    srv.hasSecret(s.id).then(setHas);
  }, [s.id]);
  const saveSecret = async () => {
    await srv.setSecret(s.id, s.user, secret);
    await srv.reset();
    setHas(!!secret);
    setSecret("");
    toast(secret ? "Сохранено в Диспетчере учётных данных Windows" : "Пароль удалён");
  };
  const test = async () => {
    setBusy(true);
    setResult(null);
    try {
      await srv.reset();
      const out = await withHostKey(s.id, s.name || s.host, () => srv.test(s.id));
      setResult({ ok: true, text: out });
    } catch (e) {
      setResult({ ok: false, text: String(e) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="col" style={{ gap: 12 }}>
      <div className="grid2">
        <div className="field">
          <label>Название</label>
          <input className="input" value={s.name} onChange={(e) => onChange({ ...s, name: e.target.value })} />
        </div>
        <div className="field">
          <label>Цвет</label>
          <ColorRow value={s.color} onChange={(color) => onChange({ ...s, color })} />
        </div>
        <div className="field">
          <label>Адрес</label>
          <input className="input mono" value={s.host} placeholder="example.com или 1.2.3.4" onChange={(e) => onChange({ ...s, host: e.target.value.trim() })} />
        </div>
        <div className="grid2" style={{ gap: 10 }}>
          <div className="field">
            <label>Порт</label>
            <input className="input mono" type="number" value={s.port} onChange={(e) => onChange({ ...s, port: Number(e.target.value) || 22 })} />
          </div>
          <div className="field">
            <label>Пользователь</label>
            <input className="input mono" value={s.user} placeholder="root" onChange={(e) => onChange({ ...s, user: e.target.value.trim() })} />
          </div>
        </div>
      </div>
      <SettingRow title="Вход">
        <Seg value={s.auth === "key" ? "key" : "password"} onChange={(v) => onChange({ ...s, auth: v })} options={[{ id: "password", label: "Пароль" }, { id: "key", label: "Ключ" }]} />
      </SettingRow>
      {s.auth === "key" && (
        <div className="field">
          <label>Файл ключа (пусто — ~/.ssh/id_ed25519, id_ecdsa или id_rsa)</label>
          <div className="row" style={{ gap: 6 }}>
            <input className="input mono" value={s.key_path ?? ""} onChange={(e) => onChange({ ...s, key_path: e.target.value })} />
            <button
              className="btn small"
              onClick={async () => {
                if (!inTauri) return;
                const p = await openDialog({ multiple: false });
                if (typeof p === "string") onChange({ ...s, key_path: p });
              }}
            >
              Обзор
            </button>
          </div>
        </div>
      )}
      <div className="field">
        <label>
          {s.auth === "key" ? "Фраза-пароль ключа (если есть)" : "Пароль"} · {has ? "сохранён в Диспетчере учётных данных Windows" : "не сохранён"}
        </label>
        <div className="row" style={{ gap: 6 }}>
          <input className="input" type="password" value={secret} placeholder={has ? "••••••••  (введи новый, чтобы заменить)" : ""} onChange={(e) => setSecret(e.target.value)} onKeyDown={(e) => e.key === "Enter" && saveSecret()} />
          <button className="btn small" onClick={saveSecret} disabled={!secret && !has}>
            {secret ? "Сохранить" : "Удалить"}
          </button>
        </div>
      </div>
      <div className="row" style={{ flexWrap: "wrap" }}>
        <button className="btn primary" onClick={test} disabled={busy || !s.host}>
          {busy ? <span className="spin"><L name="RefreshCw" size={15} /></span> : <L name="Zap" size={15} />} Проверить подключение
        </button>
        <button className="btn" onClick={() => api.openWindow("terminal", s.id)} disabled={!s.host}>
          <L name="SquareTerminal" size={15} /> Терминал
        </button>
        <button className="btn" onClick={() => api.openWindow("files", s.id)} disabled={!s.host}>
          <L name="FolderTree" size={15} /> Файлы
        </button>
        <span className="spacer" />
        <button className="btn danger" onClick={onDelete}>
          <L name="Trash2" size={15} /> Удалить сервер
        </button>
      </div>
      <AnimatePresence>
        {result && (
          <motion.div initial={{ opacity: 0, y: -4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className={"hint" + (result.ok ? "" : " warn")} style={{ whiteSpace: "pre-wrap" }}>
            <L name={result.ok ? "CircleCheck" : "CircleX"} size={14} /> {result.ok ? "Подключение работает. " : ""}
            <span className="mono">{result.text}</span>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

export function ServersSettings() {
  const [cfg, patch] = useSection("servers");
  const [openId, setOpenId] = useState<string | null>(cfg.list[0]?.id ?? null);
  const confirm = useConfirm();
  const update = (s: ServerEntry) => patch({ list: cfg.list.map((x) => (x.id === s.id ? s : x)) });
  const add = () => {
    const s: ServerEntry = { id: uid("s"), name: "Мой сервер", host: "", port: 22, user: "root", auth: "password" };
    patch({ list: [...cfg.list, s] });
    setOpenId(s.id);
  };
  const del = async (s: ServerEntry) => {
    if (!(await confirm.ask(`Удалить сервер «${s.name}»? Пароль тоже удалится из Диспетчера учётных данных.`))) return;
    await srv.deleteSecret(s.id);
    patch({ list: cfg.list.filter((x) => x.id !== s.id) });
  };
  const setSnippets = (snippets: Snippet[]) => patch({ snippets });
  return (
    <div>
      <Head title="Серверы" sub="SSH-терминал и файлы в духе FileZilla. Пароли и фразы ключей лежат в Диспетчере учётных данных Windows, в настройках — только ссылка на запись." />
      <div className="col" style={{ gap: 8 }}>
        {cfg.list.map((s) => (
          <div key={s.id} className="tile server-item">
            <button className="server-head" onClick={() => setOpenId(openId === s.id ? null : s.id)}>
              <span className="dot" style={{ background: s.color || "var(--accent)" }} />
              <span style={{ fontWeight: 600 }}>{s.name || "Без названия"}</span>
              <span className="dim mono" style={{ fontSize: 12.5 }}>{s.user ? s.user + "@" : ""}{s.host}{s.port !== 22 ? ":" + s.port : ""}</span>
              <span className="spacer" />
              <L name={openId === s.id ? "ChevronDown" : "ChevronRight"} size={16} />
            </button>
            <AnimatePresence initial={false}>
              {openId === s.id && (
                <motion.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} style={{ overflow: "hidden" }}>
                  <div style={{ padding: "4px 14px 14px" }}>
                    <ServerForm s={s} onChange={update} onDelete={() => del(s)} />
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        ))}
      </div>
      <button className="btn" style={{ marginTop: 10 }} onClick={add}>
        <L name="Plus" size={15} /> Добавить сервер
      </button>

      <div className="group-title">Сохранённые команды</div>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px" }}>Видны в терминале одним кликом. Любую можно повесить на сектор колеса действием «Команда на сервере».</div>
      <div className="col" style={{ gap: 6 }}>
        {cfg.snippets.map((sn, i) => (
          <div key={sn.id} className="row snippet-row">
            <input className="input" style={{ width: 180 }} value={sn.name} placeholder="Название" onChange={(e) => setSnippets(cfg.snippets.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
            <input className="input mono" value={sn.command} placeholder="sudo systemctl restart nginx" onChange={(e) => setSnippets(cfg.snippets.map((x, j) => (j === i ? { ...x, command: e.target.value } : x)))} />
            <button className="btn small icon ghost danger" onClick={() => setSnippets(cfg.snippets.filter((_, j) => j !== i))}>
              <L name="X" size={14} />
            </button>
          </div>
        ))}
      </div>
      <button className="btn" style={{ marginTop: 8 }} onClick={() => setSnippets([...cfg.snippets, { id: uid("c"), name: "", command: "" }])}>
        <L name="Plus" size={15} /> Добавить команду
      </button>

      <div className="group-title">Правка файлов</div>
      <SettingRow title="Чем открывать файлы с сервера" desc="Двойной клик по файлу на сервере откроет его здесь, а при сохранении файл сам зальётся обратно.">
        <select className="input" style={{ width: 240 }} value={["code", "default"].includes(cfg.editor) ? cfg.editor : "custom"} onChange={(e) => patch({ editor: e.target.value === "custom" ? "notepad.exe" : e.target.value })}>
          <option value="code">VS Code</option>
          <option value="default">Программа по умолчанию</option>
          <option value="custom">Своя программа…</option>
        </select>
      </SettingRow>
      {!["code", "default"].includes(cfg.editor) && (
        <SettingRow title="Путь к редактору">
          <input className="input mono" style={{ width: 320 }} value={cfg.editor} onChange={(e) => patch({ editor: e.target.value })} />
        </SettingRow>
      )}
      {confirm.node}
      <HostKeyDialog />
    </div>
  );
}
