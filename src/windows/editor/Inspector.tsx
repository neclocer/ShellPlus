// Панель свойств узла: иконка, подпись, цвет, тип действия и его параметры.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useMemo, useState } from "react";
import { Icon, L } from "../../components/Icon";
import { HotkeyInput, Toggle, toast } from "../../components/ui";
import { ICON_NAMES } from "../../lib/iconset";
import { api, inTauri } from "../../lib/ipc";
import { useApp } from "../../lib/store";
import type { Action, ActionType, ChainStep, WheelItem } from "../../lib/types";
import { ACTION_TYPES, defaultAction } from "./graph";

export const COLORS = ["", "#7c5cff", "#38bdf8", "#22c55e", "#f59e0b", "#f43f5e", "#ec4899", "#a3e635", "#14b8a6", "#94a3b8"];

export function IconPicker({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const list = useMemo(() => ICON_NAMES.filter((n) => n.toLowerCase().includes(q.toLowerCase())), [q]);
  const pickFile = async () => {
    if (!inTauri) return;
    const p = await openDialog({ multiple: false, filters: [{ name: "Картинки", extensions: ["png", "svg", "ico", "jpg", "jpeg", "webp", "gif"] }] });
    if (typeof p === "string") {
      try {
        onChange(await api.readImage(p));
        setOpen(false);
      } catch (e) {
        toast(String(e), "err");
      }
    }
  };
  return (
    <div style={{ position: "relative" }}>
      <button className="icon-pick" onClick={() => setOpen(!open)} title="Выбрать иконку">
        <Icon icon={value || "lucide:Circle"} size={28} />
      </button>
      <AnimatePresence>
        {open && (
          <motion.div
            className="icon-pop glass"
            initial={{ opacity: 0, y: -6, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -6, scale: 0.97 }}
            transition={{ type: "spring", stiffness: 500, damping: 32 }}
          >
            <div className="row" style={{ gap: 6 }}>
              <input className="input" autoFocus placeholder="Поиск иконки или эмодзи" value={q} onChange={(e) => setQ(e.target.value)} />
              <button className="btn small" onClick={pickFile} title="Своя картинка (PNG, SVG, ICO)">
                <L name="Image" size={14} /> Файл
              </button>
            </div>
            {q && !/^[\x00-\x7F]+$/.test(q) && q.length <= 4 && (
              <button className="btn small" style={{ marginTop: 8 }} onClick={() => (onChange(q), setOpen(false))}>
                Использовать «{q}»
              </button>
            )}
            <div className="icon-grid scroll">
              {list.map((n) => (
                <button key={n} className={"icon-cell" + (value === "lucide:" + n ? " on" : "")} title={n} onClick={() => (onChange("lucide:" + n), setOpen(false))}>
                  <Icon icon={"lucide:" + n} size={20} />
                </button>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

export function ColorRow({ value, onChange }: { value?: string; onChange: (v: string | undefined) => void }) {
  return (
    <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
      {COLORS.map((c) => (
        <button
          key={c || "auto"}
          className={"swatch" + ((value ?? "") === c ? " on" : "")}
          style={{ background: c || "conic-gradient(from 0deg, #7c5cff, #38bdf8, #22c55e, #f59e0b, #f43f5e, #7c5cff)" }}
          title={c ? c : "Цвет акцента темы"}
          onClick={() => onChange(c || undefined)}
        />
      ))}
      <input type="color" className="swatch-input" value={value || "#7c5cff"} onChange={(e) => onChange(e.target.value)} title="Свой цвет" />
    </div>
  );
}

async function browse(kind: "file" | "folder" | "exe"): Promise<string | null> {
  if (!inTauri) return null;
  const p = await openDialog({
    multiple: false,
    directory: kind === "folder",
    filters: kind === "exe" ? [{ name: "Программы и ярлыки", extensions: ["exe", "lnk", "bat", "cmd", "url"] }] : undefined,
  });
  return typeof p === "string" ? p : null;
}

export function ActionForm({ action, onChange, allowChain = true }: { action: Action; onChange: (a: Action) => void; allowChain?: boolean }) {
  const servers = useApp((s) => s.config?.servers.list ?? []);
  const [builtins, setBuiltins] = useState<{ id: string; label: string }[]>([]);
  useEffect(() => {
    api.builtins().then(setBuiltins);
  }, []);
  const types = ACTION_TYPES.filter((t) => t.type !== "submenu" && (allowChain || t.type !== "chain"));
  const typeSelect = (
    <div className="field">
      <label>Что делать</label>
      <select className="input" value={action.type} onChange={(e) => onChange(defaultAction(e.target.value as ActionType))}>
        {action.type === "none" && <option value="none">— выбери —</option>}
        {types.map((t) => (
          <option key={t.type} value={t.type}>
            {t.label}
          </option>
        ))}
      </select>
    </div>
  );
  const a = action;
  return (
    <div className="col" style={{ gap: 12 }}>
      {typeSelect}
      {a.type === "launch" && (
        <>
          <div className="field">
            <label>Программа (путь к .exe или ярлыку)</label>
            <div className="row" style={{ gap: 6 }}>
              <input className="input" value={a.path} placeholder="C:\Program Files\…\app.exe" onChange={(e) => onChange({ ...a, path: e.target.value })} />
              <button className="btn small" onClick={async () => { const p = await browse("exe"); if (p) onChange({ ...a, path: p }); }}>Обзор</button>
            </div>
          </div>
          <div className="field">
            <label>Аргументы</label>
            <input className="input" value={a.args ?? ""} onChange={(e) => onChange({ ...a, args: e.target.value })} />
          </div>
          <div className="row">
            <Toggle on={!!a.admin} onChange={(v) => onChange({ ...a, admin: v })} />
            <span>От имени администратора</span>
          </div>
        </>
      )}
      {a.type === "open" && (
        <div className="field">
          <label>Папка или файл</label>
          <input className="input" value={a.path} placeholder="C:\Users\…\Downloads" onChange={(e) => onChange({ ...a, path: e.target.value })} />
          <div className="row" style={{ gap: 6 }}>
            <button className="btn small" onClick={async () => { const p = await browse("folder"); if (p) onChange({ ...a, path: p }); }}>Папка…</button>
            <button className="btn small" onClick={async () => { const p = await browse("file"); if (p) onChange({ ...a, path: p }); }}>Файл…</button>
          </div>
        </div>
      )}
      {a.type === "url" && (
        <div className="field">
          <label>Адрес</label>
          <input className="input" value={a.url} placeholder="https://…" onChange={(e) => onChange({ ...a, url: e.target.value })} />
        </div>
      )}
      {a.type === "hotkey" && (
        <div className="field">
          <label>Сочетание (нажми в поле или впиши, например Ctrl+Shift+Esc)</label>
          <HotkeyInput value={a.keys} onChange={(v) => onChange({ ...a, keys: v })} />
          <input className="input mono" value={a.keys} placeholder="Ctrl+Shift+Esc" onChange={(e) => onChange({ ...a, keys: e.target.value })} />
        </div>
      )}
      {a.type === "text" && (
        <div className="field">
          <label>Текст вставится в активное окно</label>
          <textarea className="input" value={a.text} rows={4} onChange={(e) => onChange({ ...a, text: e.target.value })} />
        </div>
      )}
      {a.type === "script" && (
        <>
          <div className="field">
            <label>Язык</label>
            <select className="input" value={a.shell} onChange={(e) => onChange({ ...a, shell: e.target.value as "powershell" | "cmd" | "bat" })}>
              <option value="powershell">PowerShell</option>
              <option value="cmd">Командная строка (cmd)</option>
              <option value="bat">Файл .bat</option>
            </select>
          </div>
          <div className="field">
            <label>Скрипт</label>
            <textarea className="input mono" value={a.code} rows={6} spellCheck={false} onChange={(e) => onChange({ ...a, code: e.target.value })} />
          </div>
          <div className="row">
            <Toggle on={!!a.hidden} onChange={(v) => onChange({ ...a, hidden: v })} />
            <span>Скрытое окно</span>
          </div>
        </>
      )}
      {a.type === "server_command" && (
        <>
          <div className="field">
            <label>Сервер</label>
            <select className="input" value={a.server} onChange={(e) => onChange({ ...a, server: e.target.value })}>
              <option value="">— выбери сервер —</option>
              {servers.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
            {servers.length === 0 && <span className="dim" style={{ fontSize: 12 }}>Добавь сервер в настройках → Серверы</span>}
          </div>
          <div className="field">
            <label>Команда</label>
            <textarea className="input mono" value={a.command} rows={3} spellCheck={false} placeholder="sudo systemctl restart nginx" onChange={(e) => onChange({ ...a, command: e.target.value })} />
          </div>
          <div className="row">
            <Toggle on={!!a.show_output} onChange={(v) => onChange({ ...a, show_output: v })} />
            <span>Показать вывод в острове</span>
          </div>
        </>
      )}
      {a.type === "builtin" && (
        <>
          <div className="field">
            <label>Действие</label>
            <select className="input" value={a.name} onChange={(e) => onChange({ ...a, name: e.target.value })}>
              {builtins.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.label}
                </option>
              ))}
            </select>
          </div>
          {a.name === "timer" && (
            <div className="field">
              <label>Минут</label>
              <input className="input" value={a.arg ?? "25"} onChange={(e) => onChange({ ...a, arg: e.target.value })} />
            </div>
          )}
        </>
      )}
      {a.type === "chain" && <ChainEditor steps={a.steps} onChange={(steps) => onChange({ ...a, steps })} />}
    </div>
  );
}

function ChainEditor({ steps, onChange }: { steps: ChainStep[]; onChange: (s: ChainStep[]) => void }) {
  const set = (i: number, s: ChainStep) => onChange(steps.map((x, j) => (j === i ? s : x)));
  return (
    <div className="col" style={{ gap: 10 }}>
      {steps.map((s, i) => (
        <div key={i} className="chain-step">
          <div className="row" style={{ marginBottom: 8 }}>
            <span className="badge">Шаг {i + 1}</span>
            <span className="spacer" />
            <button className="btn small icon ghost" disabled={i === 0} title="Выше" onClick={() => { const n = [...steps]; [n[i - 1], n[i]] = [n[i], n[i - 1]]; onChange(n); }}>
              <L name="ArrowUp" size={14} />
            </button>
            <button className="btn small icon ghost danger" title="Убрать шаг" onClick={() => onChange(steps.filter((_, j) => j !== i))}>
              <L name="X" size={14} />
            </button>
          </div>
          <div className="field" style={{ marginBottom: 8 }}>
            <label>Пауза перед шагом, мс</label>
            <input className="input" type="number" min={0} step={100} value={s.delay_ms} onChange={(e) => set(i, { ...s, delay_ms: Math.max(0, Number(e.target.value) || 0) })} />
          </div>
          <ActionForm action={s.action} allowChain={false} onChange={(action) => set(i, { ...s, action })} />
        </div>
      ))}
      <button className="btn" onClick={() => onChange([...steps, { action: { type: "none" }, delay_ms: steps.length ? 300 : 0 }])}>
        <L name="Plus" size={15} /> Добавить шаг
      </button>
    </div>
  );
}

export function ItemInspector({ item, onChange, onDelete, problem }: { item: WheelItem; onChange: (it: WheelItem) => void; onDelete: () => void; problem?: string }) {
  const [busy, setBusy] = useState(false);
  const test = async () => {
    setBusy(true);
    try {
      const out = await api.runAction(item.action);
      toast(out ? `Готово: ${out.slice(0, 200)}` : "Выполнено");
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };
  const isSub = item.action.type === "submenu";
  return (
    <div className="col" style={{ gap: 14 }}>
      <div className="row" style={{ gap: 12, alignItems: "flex-start" }}>
        <IconPicker value={item.icon} onChange={(icon) => onChange({ ...item, icon })} />
        <div className="field grow">
          <label>Подпись</label>
          <input className="input" value={item.label} onChange={(e) => onChange({ ...item, label: e.target.value })} />
        </div>
      </div>
      <div className="field">
        <label>Цвет</label>
        <ColorRow value={item.color} onChange={(color) => onChange({ ...item, color })} />
      </div>
      {problem && (
        <div className="hint warn">
          <L name="TriangleAlert" size={14} /> {problem}
        </div>
      )}
      {isSub ? (
        <div className="hint">
          <L name="Network" size={14} /> Это подменю: тяни нити от точки справа у узла к действиям — они станут вторым кольцом.
          <button className="btn small" style={{ marginTop: 8 }} onClick={() => onChange({ ...item, action: { type: "none" }, children: undefined })}>
            Сделать обычным действием
          </button>
        </div>
      ) : (
        <>
          <ActionForm action={item.action} onChange={(action) => onChange({ ...item, action })} />
          <div className="row">
            <button className="btn primary" onClick={test} disabled={busy || item.action.type === "none"}>
              <L name="Play" size={15} /> Проверить
            </button>
            <button className="btn" title="Превратить в подменю" onClick={() => onChange({ ...item, action: { type: "submenu" }, children: item.children ?? [] })}>
              <L name="Network" size={15} /> В подменю
            </button>
          </div>
        </>
      )}
      <div className="spacer" />
      <button className="btn danger" onClick={onDelete}>
        <L name="Trash2" size={15} /> Удалить узел
      </button>
    </div>
  );
}
