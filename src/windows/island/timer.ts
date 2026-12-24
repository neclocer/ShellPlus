import { create } from "zustand";

interface TimerState {
  /** Время окончания (ms), если идёт */
  endAt: number | null;
  /** Остаток на паузе (ms) */
  left: number;
  total: number;
  label: string;
  start: (ms: number, label?: string) => void;
  pause: () => void;
  resume: () => void;
  reset: () => void;
  add: (ms: number) => void;
}

export const useTimer = create<TimerState>((set, get) => ({
  endAt: null,
  left: 0,
  total: 0,
  label: "",
  start: (ms, label = "") => set({ endAt: Date.now() + ms, left: ms, total: ms, label }),
  pause: () => {
    const { endAt } = get();
    if (endAt) set({ endAt: null, left: Math.max(0, endAt - Date.now()) });
  },
  resume: () => {
    const { left } = get();
    if (left > 0) set({ endAt: Date.now() + left });
  },
  reset: () => set({ endAt: null, left: 0, total: 0, label: "" }),
  add: (ms) => {
    const { endAt, left, total } = get();
    if (endAt) set({ endAt: endAt + ms, total: total + ms });
    else if (left > 0) set({ left: left + ms, total: total + ms });
    else set({ endAt: Date.now() + ms, left: ms, total: ms });
  },
}));

export function timerLeft(s: { endAt: number | null; left: number }): number {
  return s.endAt ? Math.max(0, s.endAt - Date.now()) : s.left;
}

/** Короткий мягкий сигнал окончания таймера (без файлов звуков). */
export function chime() {
  try {
    const ctx = new AudioContext();
    const notes = [880, 1174.66, 1567.98];
    notes.forEach((f, i) => {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = "sine";
      o.frequency.value = f;
      const t = ctx.currentTime + i * 0.16;
      g.gain.setValueAtTime(0, t);
      g.gain.linearRampToValueAtTime(0.18, t + 0.02);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.6);
      o.connect(g).connect(ctx.destination);
      o.start(t);
      o.stop(t + 0.65);
    });
    setTimeout(() => ctx.close(), 1500);
  } catch {
    /* звук недоступен — не страшно */
  }
}
