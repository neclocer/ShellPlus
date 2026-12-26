import { useEffect } from "react";
import { inTauri, invoke, on } from "./ipc";

export const BANDS = 32;

export const spectrum = {
  bands: new Float32Array(BANDS),
  level: 0,
  bass: 0,
  at: 0,
};

let listeners = 0;
let unlisten: Promise<() => void> | null = null;
let demoTimer = 0;

function startDemo() {
  const t0 = performance.now();
  demoTimer = window.setInterval(() => {
    const t = (performance.now() - t0) / 1000;
    const beat = Math.max(0, Math.sin(t * 7.5)) ** 6;
    for (let i = 0; i < BANDS; i++) {
      const base = 0.75 - i / BANDS / 1.6;
      spectrum.bands[i] = Math.max(0, Math.min(1, base * (0.55 + 0.45 * Math.sin(t * (1.2 + i * 0.17) + i)) + (i < 6 ? beat * 0.35 : 0)));
    }
    spectrum.level = 0.4 + beat * 0.5;
    spectrum.bass = beat;
    spectrum.at = Date.now();
  }, 33);
}

export function useSpectrum(who: "island" | "widgets" | "wallpaper" | "dock", active: boolean) {
  useEffect(() => {
    if (!active) return;
    listeners++;
    if (listeners === 1) {
      if (inTauri) {
        unlisten = on<{ bands: number[]; level: number; bass: number }>("audio://spectrum", (p) => {
          for (let i = 0; i < BANDS; i++) spectrum.bands[i] = p.bands[i] ?? 0;
          spectrum.level = p.level;
          spectrum.bass = p.bass;
          spectrum.at = Date.now();
        });
      } else startDemo();
    }
    if (inTauri && who !== "wallpaper") invoke("audio_listen", { who, on: true }).catch(() => {});
    return () => {
      listeners--;
      if (listeners === 0) {
        unlisten?.then((f) => f());
        unlisten = null;
        clearInterval(demoTimer);
        if (inTauri && who !== "wallpaper") invoke("audio_listen", { who, on: false }).catch(() => {});
      }
    };
  }, [who, active]);
}

export function fresh() {
  return Date.now() - spectrum.at < 600;
}

export function sampleBands(n: number, out: number[] = []): number[] {
  out.length = n;
  const stale = !fresh();
  for (let i = 0; i < n; i++) {
    const a = Math.floor((i / n) ** 1.15 * BANDS);
    const b = Math.max(a + 1, Math.floor(((i + 1) / n) ** 1.15 * BANDS));
    let m = 0;
    for (let k = a; k < Math.min(b, BANDS); k++) m = Math.max(m, spectrum.bands[k]);
    out[i] = stale ? 0 : m;
  }
  return out;
}
