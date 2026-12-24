import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion } from "framer-motion";
import { Minus, Square, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { create } from "zustand";
import { inTauri } from "../lib/ipc";
import { comboFromEvent } from "../lib/util";

export function Toggle({ on, onChange, title }: { on: boolean; onChange: (v: boolean) => void; title?: string }) {
  return <button type="button" title={title} className={"toggle" + (on ? " on" : "")} onClick={() => onChange(!on)} aria-pressed={on} />;
}

export function Seg<T extends string | number>({ value, options, onChange }: { value: T; options: { id: T; label: ReactNode }[]; onChange: (v: T) => void }) {
  return (
    <div className="seg">
      {options.map((o) => (
        <button key={String(o.id)} className={o.id === value ? "on" : ""} onClick={() => onChange(o.id)} type="button">
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Slider({ value, min, max, step = 1, onChange, suffix = "" }: { value: number; min: number; max: number; step?: number; onChange: (v: number) => void; suffix?: string }) {
  const p = ((value - min) / (max - min)) * 100;
  return (
    <div className="row" style={{ gap: 12 }}>
      <input type="range" min={min} max={max} step={step} value={value} style={{ ["--p" as string]: `${p}%` }} onChange={(e) => onChange(Number(e.target.value))} />
      <span className="num dim" style={{ minWidth: 48, textAlign: "right" }}>
        {Number.isInteger(step) ? value : value.toFixed(2)}
        {suffix}
      </span>
    </div>
  );
}

/** Строка настройки: подпись и описание слева, управление справа. */
export function SettingRow({ title, desc, children }: { title: ReactNode; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="setting-row">
      <div className="grow">
        <div className="setting-title">{title}</div>
        {desc && <div className="setting-desc">{desc}</div>}
      </div>
      <div className="setting-ctl">{children}</div>
    </div>
  );
}

/** Поле для записи сочетания клавиш: нажми сочетание — оно запишется. */
export function HotkeyInput({ value, onChange, placeholder = "Нажми сочетание" }: { value: string; onChange: (v: string) => void; placeholder?: string }) {
  const [rec, setRec] = useState(false);
  return (
    <div className="row" style={{ gap: 6 }}>
      <input
        className="input mono"
        readOnly
        value={rec ? "…" : value}
        placeholder={placeholder}
        onFocus={() => setRec(true)}
        onBlur={() => setRec(false)}
        onKeyDown={(e) => {
          e.preventDefault();
          if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
            (e.target as HTMLInputElement).blur();
            return;
          }
          const c = comboFromEvent(e);
          if (c) {
            onChange(c);
            (e.target as HTMLInputElement).blur();
          }
        }}
        style={{ cursor: "pointer" }}
      />
      {value && (
        <button className="btn small icon ghost" title="Очистить" onClick={() => onChange("")}>
          <X size={14} />
        </button>
      )}
    </div>
  );
}

export function TitleBar({ title, children }: { title: ReactNode; children?: ReactNode }) {
  const w = inTauri ? getCurrentWindow() : null;
  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="title" data-tauri-drag-region>
        {title}
      </div>
      <div className="spacer" data-tauri-drag-region />
      {children}
      <button className="wbtn" onClick={() => w?.minimize()} title="Свернуть">
        <Minus size={15} />
      </button>
      <button className="wbtn" onClick={() => w?.toggleMaximize()} title="Развернуть">
        <Square size={12} />
      </button>
      <button className="wbtn close" onClick={() => w?.close()} title="Закрыть">
        <X size={16} />
      </button>
    </div>
  );
}

// ---------------- Тосты ----------------

interface Toast {
  id: number;
  text: string;
  kind: "info" | "err";
}
const useToasts = create<{ list: Toast[] }>(() => ({ list: [] }));
let tid = 1;
export function toast(text: string, kind: "info" | "err" = "info") {
  const id = tid++;
  useToasts.setState((s) => ({ list: [...s.list, { id, text, kind }] }));
  setTimeout(() => useToasts.setState((s) => ({ list: s.list.filter((t) => t.id !== id) })), kind === "err" ? 6000 : 3000);
}
export function Toasts() {
  const list = useToasts((s) => s.list);
  return (
    <div className="toast-stack">
      <AnimatePresence>
        {list.map((t) => (
          <motion.div
            key={t.id}
            className={"toast glass " + t.kind}
            initial={{ opacity: 0, y: 12, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.96 }}
            transition={{ type: "spring", stiffness: 500, damping: 34 }}
          >
            {t.text}
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}

/** Подтверждение действия в стиле программы. */
export function useConfirm() {
  const [state, setState] = useState<{ text: string; resolve: (v: boolean) => void } | null>(null);
  const ask = (text: string) => new Promise<boolean>((resolve) => setState({ text, resolve }));
  const node = (
    <AnimatePresence>
      {state && (
        <motion.div className="confirm-veil" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
          <motion.div className="confirm glass" initial={{ scale: 0.9 }} animate={{ scale: 1 }} exit={{ scale: 0.95 }} transition={{ type: "spring", stiffness: 500, damping: 30 }}>
            <div style={{ marginBottom: 14 }}>{state.text}</div>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn" onClick={() => (state.resolve(false), setState(null))}>
                Отмена
              </button>
              <button className="btn primary" autoFocus onClick={() => (state.resolve(true), setState(null))}>
                Да
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
  return { ask, node };
}

/** Закрытие по Esc для всплывающих окон. */
export function useEsc(cb: () => void) {
  useEffect(() => {
    const h = (e: KeyboardEvent) => e.key === "Escape" && cb();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [cb]);
}
