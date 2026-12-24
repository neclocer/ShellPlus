import { useEffect, useRef, useState } from "react";

export function uid(prefix = "n"): string {
  return prefix + Math.random().toString(36).slice(2, 9) + Date.now().toString(36).slice(-3);
}

export function fmtTime(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

export function clock(d = new Date()): string {
  return d.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
}

/** Текущее время, обновляется раз в `every` мс (по умолчанию — к началу минуты). */
export function useNow(every = 0): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let t: number;
    const tick = () => {
      setNow(new Date());
      const delay = every > 0 ? every : 60_000 - (Date.now() % 60_000) + 20;
      t = window.setTimeout(tick, delay);
    };
    const delay = every > 0 ? every : 60_000 - (Date.now() % 60_000) + 20;
    t = window.setTimeout(tick, delay);
    return () => clearTimeout(t);
  }, [every]);
  return now;
}

/** Перерисовка каждый кадр (или с ограничением fps), пока `active`. */
export function useFrame(active: boolean, fps = 30): number {
  const [t, setT] = useState(0);
  useEffect(() => {
    if (!active) return;
    let raf = 0;
    let last = 0;
    const loop = (ts: number) => {
      if (ts - last >= 1000 / fps) {
        last = ts;
        setT(ts);
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [active, fps]);
  return t;
}

export function useDebounced<T>(fn: (v: T) => void, ms: number) {
  const t = useRef<number | undefined>(undefined);
  const f = useRef(fn);
  f.current = fn;
  return (v: T) => {
    clearTimeout(t.current);
    t.current = window.setTimeout(() => f.current(v), ms);
  };
}

export function clamp(v: number, a: number, b: number) {
  return Math.min(b, Math.max(a, v));
}

/** Хоткей из события клавиатуры: "Ctrl+Shift+K". Пусто, если нажат только модификатор. */
export function comboFromEvent(e: KeyboardEvent | React.KeyboardEvent): string {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Win");
  const code = e.code;
  let key = "";
  if (/^Key[A-Z]$/.test(code)) key = code.slice(3);
  else if (/^Digit\d$/.test(code)) key = code.slice(5);
  else if (/^F\d{1,2}$/.test(code)) key = code;
  else if (/^Numpad\d$/.test(code)) key = code;
  else {
    const map: Record<string, string> = {
      Escape: "Esc", Space: "Space", Enter: "Enter", Tab: "Tab", Backspace: "Backspace", Delete: "Delete",
      Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
      ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
      Minus: "Minus", Equal: "Plus", Comma: "Comma", Period: "Period", Backquote: "Backquote",
    };
    key = map[code] ?? "";
  }
  if (!key) return "";
  return [...mods, key].join("+");
}

/** Средний «живой» цвет картинки (для акцента из обложки). */
export async function dominantColor(src: string): Promise<string | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const c = document.createElement("canvas");
        c.width = c.height = 24;
        const ctx = c.getContext("2d")!;
        ctx.drawImage(img, 0, 0, 24, 24);
        const d = ctx.getImageData(0, 0, 24, 24).data;
        let best = { score: -1, r: 124, g: 92, b: 255 };
        // Берём самый насыщенный и не слишком тёмный пиксель среди усреднённых блоков 4×4.
        for (let by = 0; by < 6; by++)
          for (let bx = 0; bx < 6; bx++) {
            let r = 0, g = 0, b = 0;
            for (let y = 0; y < 4; y++)
              for (let x = 0; x < 4; x++) {
                const i = ((by * 4 + y) * 24 + bx * 4 + x) * 4;
                r += d[i]; g += d[i + 1]; b += d[i + 2];
              }
            r /= 16; g /= 16; b /= 16;
            const max = Math.max(r, g, b), min = Math.min(r, g, b);
            const sat = max === 0 ? 0 : (max - min) / max;
            const score = sat * 2 + max / 255 - (max < 60 ? 2 : 0);
            if (score > best.score) best = { score, r, g, b };
          }
        const hex = "#" + [best.r, best.g, best.b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
        resolve(hex);
      } catch {
        resolve(null);
      }
    };
    img.onerror = () => resolve(null);
    img.src = src;
  });
}
