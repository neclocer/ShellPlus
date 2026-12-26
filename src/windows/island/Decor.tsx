import { memo, useMemo } from "react";

export type Season = "newyear" | "winter" | "spring" | "summer" | "autumn";

export function seasonFor(setting: string | undefined, d = new Date()): Season | null {
  if (!setting || setting === "off") return null;
  if (setting !== "auto") return setting as Season;
  const m = d.getMonth();
  const day = d.getDate();
  if ((m === 11 && day >= 15) || (m === 0 && day <= 14)) return "newyear";
  if (m === 11 || m <= 1) return "winter";
  if (m <= 4) return "spring";
  if (m <= 7) return "summer";
  return "autumn";
}

const GARLAND = ["#ef4444", "#facc15", "#22c55e", "#3b82f6", "#e879f9"];

export const Decor = memo(function Decor({ season, width, height, open }: { season: Season; width: number; height: number; open: boolean }) {
  const lights = useMemo(() => Math.max(6, Math.round(width / 26)), [width]);
  const flakes = useMemo(() => Array.from({ length: open ? 18 : 7 }, (_, i) => ({ x: (i * 37) % 100, d: 3 + ((i * 7) % 5), delay: -((i * 1.3) % 6), s: 0.6 + ((i * 3) % 5) / 6 })), [open]);
  if (season === "newyear") {
    return (
      <div className="decor garland" aria-hidden>
        <svg width="100%" height="14" viewBox={`0 0 ${width} 14`} preserveAspectRatio="none">
          <path d={`M0 2 ${Array.from({ length: lights }, (_, i) => `Q ${((i + 0.5) * width) / lights} 9 ${((i + 1) * width) / lights} 2`).join(" ")}`} fill="none" stroke="rgba(255,255,255,.25)" strokeWidth="1" />
        </svg>
        {Array.from({ length: lights }, (_, i) => (
          <i key={i} style={{ left: `${((i + 0.5) / lights) * 100}%`, background: GARLAND[i % GARLAND.length], color: GARLAND[i % GARLAND.length], animationDelay: `${(i % 3) * 0.5}s` }} />
        ))}
      </div>
    );
  }
  const glyph = season === "winter" ? "❄" : season === "spring" ? "✿" : season === "autumn" ? "❦" : "✦";
  return (
    <div className={"decor fall " + season} aria-hidden style={{ height }}>
      {flakes.map((f, i) => (
        <i key={i} style={{ left: `${f.x}%`, animationDuration: `${f.d}s`, animationDelay: `${f.delay}s`, fontSize: `${f.s * 10}px` }}>{glyph}</i>
      ))}
    </div>
  );
});
