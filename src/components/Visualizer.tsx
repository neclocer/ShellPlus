import { useEffect, useRef } from "react";
import { fresh, sampleBands, spectrum, useSpectrum } from "../lib/spectrum";
import { hexToRgb } from "../lib/theme";

export const VIS_STYLES: { id: string; name: string }[] = [
  { id: "bars", name: "Столбики" },
  { id: "mirror", name: "Зеркало" },
  { id: "wave", name: "Волна" },
  { id: "glow", name: "Неоновая линия" },
  { id: "circle", name: "Круг" },
  { id: "rays", name: "Лучи" },
  { id: "dots", name: "Точки" },
  { id: "led", name: "Эквалайзер LED" },
  { id: "blob", name: "Капля" },
  { id: "rings", name: "Кольца" },
  { id: "skyline", name: "Город" },
  { id: "spiral", name: "Спираль" },
];

type Who = "island" | "widgets" | "wallpaper" | "dock";

export function Visualizer({
  who,
  style = "bars",
  bars = 24,
  color,
  fps = 30,
  active = true,
  className,
  cover,
}: {
  who: Who;
  style?: string;
  bars?: number;
  color?: string;
  fps?: number;
  active?: boolean;
  className?: string;
  cover?: string | null;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useSpectrum(who, active);
  useEffect(() => {
    const c = ref.current;
    if (!c || !active) return;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    let raf = 0;
    let last = 0;
    let rot = 0;
    const vals: number[] = [];
    const peaks: number[] = [];
    const accent = color || getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#7c5cff";
    const [r, g, b] = hexToRgb(accent.startsWith("#") ? accent : "#7c5cff");
    const rgba = (a: number) => `rgba(${r},${g},${b},${a})`;
    const frame = (ts: number) => {
      raf = requestAnimationFrame(frame);
      if (ts - last < 1000 / fps) return;
      last = ts;
      const dpr = window.devicePixelRatio || 1;
      const W = Math.max(1, Math.round(c.clientWidth * dpr));
      const H = Math.max(1, Math.round(c.clientHeight * dpr));
      if (c.width !== W || c.height !== H) {
        c.width = W;
        c.height = H;
      }
      ctx.clearRect(0, 0, W, H);
      sampleBands(bars, vals);
      if (!fresh()) {
        const t = ts / 1000;
        for (let i = 0; i < bars; i++) vals[i] = 0.04 + 0.03 * Math.sin(t * 2 + i * 0.6);
      }
      for (let i = 0; i < bars; i++) peaks[i] = Math.max(vals[i], (peaks[i] ?? 0) - 0.012);
      rot += 0.002 + spectrum.bass * 0.01;
      draw(ctx, style, vals, peaks, W, H, dpr, rgba, rot);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [style, bars, color, fps, active]);
  return (
    <div className={className} style={{ position: "relative", width: "100%", height: "100%" }}>
      {cover && <img src={cover} alt="" style={{ position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover", filter: "blur(40px) brightness(.45)", transform: "scale(1.2)" }} />}
      <canvas ref={ref} style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }} />
    </div>
  );
}

function draw(
  ctx: CanvasRenderingContext2D,
  style: string,
  v: number[],
  peaks: number[],
  W: number,
  H: number,
  dpr: number,
  rgba: (a: number) => string,
  rot: number,
) {
  const n = v.length;
  const grad = ctx.createLinearGradient(0, H, 0, 0);
  grad.addColorStop(0, rgba(0.95));
  grad.addColorStop(1, rgba(0.35));
  ctx.fillStyle = grad;
  ctx.strokeStyle = rgba(0.95);
  ctx.lineCap = "round";
  const cx = W / 2;
  const cy = H / 2;
  const R = Math.min(W, H);
  switch (style) {
    case "mirror": {
      const bw = W / n;
      for (let i = 0; i < n; i++) {
        const h = Math.max(2 * dpr, v[i] * H * 0.48);
        roundRect(ctx, i * bw + bw * 0.18, cy - h, bw * 0.64, h * 2, bw * 0.3);
      }
      break;
    }
    case "wave":
    case "glow": {
      ctx.lineWidth = (style === "glow" ? 3 : 2) * dpr;
      if (style === "glow") {
        ctx.shadowColor = rgba(1);
        ctx.shadowBlur = 14 * dpr;
      }
      ctx.beginPath();
      for (let i = 0; i <= n; i++) {
        const x = (i / n) * W;
        const val = v[Math.min(i, n - 1)];
        const y = cy - (i % 2 ? 1 : -1) * val * H * 0.42;
        if (i === 0) ctx.moveTo(x, cy);
        else {
          const px = ((i - 0.5) / n) * W;
          ctx.quadraticCurveTo(px, y, x, cy + (y - cy) * 0.3);
        }
      }
      ctx.stroke();
      ctx.shadowBlur = 0;
      if (style === "wave") {
        ctx.lineTo(W, H);
        ctx.lineTo(0, H);
        ctx.closePath();
        ctx.fillStyle = rgba(0.18);
        ctx.fill();
      }
      break;
    }
    case "circle":
    case "rays": {
      const base = R * 0.22;
      ctx.lineWidth = Math.max(2 * dpr, ((Math.PI * 2 * base) / (n * 2)) * 0.6);
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(rot);
      for (let k = 0; k < 2; k++)
        for (let i = 0; i < n; i++) {
          const a = ((i + k * n) / (n * 2)) * Math.PI * 2;
          const len = (style === "rays" ? R * 0.32 : R * 0.22) * v[k ? n - 1 - i : i] + 3 * dpr;
          ctx.strokeStyle = rgba(0.45 + v[i] * 0.55);
          ctx.beginPath();
          ctx.moveTo(Math.cos(a) * base, Math.sin(a) * base);
          ctx.lineTo(Math.cos(a) * (base + len), Math.sin(a) * (base + len));
          ctx.stroke();
        }
      ctx.restore();
      ctx.beginPath();
      ctx.arc(cx, cy, base * (0.92 + spectrum.bass * 0.12), 0, Math.PI * 2);
      ctx.strokeStyle = rgba(0.6);
      ctx.lineWidth = 2 * dpr;
      ctx.stroke();
      break;
    }
    case "dots": {
      const bw = W / n;
      const rows = Math.max(4, Math.floor(H / (bw * 0.9)));
      for (let i = 0; i < n; i++) {
        const lit = Math.round(v[i] * rows);
        for (let j = 0; j < rows; j++) {
          ctx.fillStyle = j < lit ? rgba(0.4 + (j / rows) * 0.6) : rgba(0.08);
          ctx.beginPath();
          ctx.arc(i * bw + bw / 2, H - (j + 0.5) * (H / rows), Math.min(bw, H / rows) * 0.32, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      break;
    }
    case "led": {
      const bw = W / n;
      const rows = 14;
      const rh = H / rows;
      for (let i = 0; i < n; i++) {
        const lit = Math.round(v[i] * rows);
        const pk = Math.round(peaks[i] * rows);
        for (let j = 0; j < rows; j++) {
          const hot = j > rows * 0.78 ? "rgba(248,113,113," : j > rows * 0.55 ? "rgba(250,204,21," : null;
          const on = j < lit || j === pk - 1;
          ctx.fillStyle = on ? (hot ? hot + "0.95)" : rgba(0.9)) : rgba(0.07);
          ctx.fillRect(i * bw + bw * 0.12, H - (j + 1) * rh + rh * 0.15, bw * 0.76, rh * 0.7);
        }
      }
      break;
    }
    case "blob": {
      ctx.beginPath();
      const base = R * 0.26;
      for (let i = 0; i <= n * 2; i++) {
        const k = i % (n * 2);
        const val = v[k < n ? k : n * 2 - 1 - k];
        const a = (i / (n * 2)) * Math.PI * 2 + rot;
        const rr = base + val * R * 0.18;
        const x = cx + Math.cos(a) * rr;
        const y = cy + Math.sin(a) * rr;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.closePath();
      const rg = ctx.createRadialGradient(cx, cy, 0, cx, cy, base * 1.6);
      rg.addColorStop(0, rgba(0.9));
      rg.addColorStop(1, rgba(0.2));
      ctx.fillStyle = rg;
      ctx.shadowColor = rgba(1);
      ctx.shadowBlur = 30 * dpr;
      ctx.fill();
      ctx.shadowBlur = 0;
      break;
    }
    case "rings": {
      const k = 6;
      for (let i = 0; i < k; i++) {
        const val = v[Math.floor((i / k) * n)];
        ctx.beginPath();
        ctx.arc(cx, cy, R * (0.08 + i * 0.07) * (1 + val * 0.35), 0, Math.PI * 2);
        ctx.lineWidth = (1.5 + val * 6) * dpr;
        ctx.strokeStyle = rgba(0.2 + val * 0.8);
        ctx.stroke();
      }
      break;
    }
    case "skyline": {
      const bw = W / n;
      for (let i = 0; i < n; i++) {
        const h = Math.max(3 * dpr, v[i] * H * 0.9);
        ctx.fillStyle = rgba(0.25 + v[i] * 0.6);
        ctx.fillRect(i * bw, H - h, bw - dpr, h);
        ctx.fillStyle = "rgba(255,240,180,.7)";
        for (let y = H - h + 4 * dpr; y < H - 4 * dpr; y += 7 * dpr)
          for (let x = i * bw + 3 * dpr; x < (i + 1) * bw - 4 * dpr; x += 6 * dpr) if ((x * 7 + y * 13 + i) % 5 < 1.4) ctx.fillRect(x, y, 2 * dpr, 3 * dpr);
      }
      break;
    }
    case "spiral": {
      ctx.save();
      ctx.translate(cx, cy);
      for (let i = 0; i < n * 3; i++) {
        const val = v[i % n];
        const a = i * 0.35 + rot * 3;
        const rr = (i / (n * 3)) * R * 0.45;
        ctx.fillStyle = rgba(0.3 + val * 0.7);
        ctx.beginPath();
        ctx.arc(Math.cos(a) * rr, Math.sin(a) * rr, (1.5 + val * 6) * dpr, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.restore();
      break;
    }
    default: {
      const bw = W / n;
      for (let i = 0; i < n; i++) {
        const h = Math.max(2 * dpr, v[i] * H * 0.95);
        roundRect(ctx, i * bw + bw * 0.15, H - h, bw * 0.7, h, Math.min(bw * 0.35, 6 * dpr));
        ctx.fillStyle = rgba(0.9);
        ctx.fillRect(i * bw + bw * 0.15, H - peaks[i] * H * 0.95 - 3 * dpr, bw * 0.7, 2 * dpr);
        ctx.fillStyle = grad;
      }
    }
  }
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
  ctx.fill();
}
