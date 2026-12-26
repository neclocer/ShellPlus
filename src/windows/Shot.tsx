import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useRef, useState } from "react";
import { L } from "../components/Icon";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore, useApp } from "../lib/store";
import "./shot.css";

interface Meta {
  path: string;
  mode: string;
  width: number;
  height: number;
  windows: [number, number, number, number][];
  stamp: number;
}

type Tool = "arrow" | "rect" | "text" | "marker" | "blur" | "number";
interface Pt { x: number; y: number }
type Shape =
  | { t: "arrow" | "rect" | "blur"; a: Pt; b: Pt; color: string }
  | { t: "marker"; pts: Pt[]; color: string }
  | { t: "text"; a: Pt; text: string; color: string }
  | { t: "number"; a: Pt; n: number; color: string };
interface Sel { x: number; y: number; w: number; h: number }

const COLORS = ["#f43f5e", "#f59e0b", "#22c55e", "#38bdf8", "#7c5cff", "#ffffff", "#111111"];
const TOOLS: { id: Tool; icon: string; name: string }[] = [
  { id: "arrow", icon: "ArrowUp", name: "Стрелка" },
  { id: "rect", icon: "Square", name: "Рамка" },
  { id: "text", icon: "Type", name: "Текст" },
  { id: "marker", icon: "Pencil", name: "Маркер" },
  { id: "blur", icon: "EyeOff", name: "Размытие" },
  { id: "number", icon: "CircleDot", name: "Номерок" },
];

function norm(a: Pt, b: Pt): Sel {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
}

function drawArrow(ctx: CanvasRenderingContext2D, a: Pt, b: Pt, w: number) {
  const ang = Math.atan2(b.y - a.y, b.x - a.x);
  const head = Math.max(14, w * 4);
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x - Math.cos(ang) * head * 0.6, b.y - Math.sin(ang) * head * 0.6);
  ctx.stroke();
  ctx.beginPath();
  ctx.moveTo(b.x, b.y);
  ctx.lineTo(b.x - head * Math.cos(ang - 0.45), b.y - head * Math.sin(ang - 0.45));
  ctx.lineTo(b.x - head * Math.cos(ang + 0.45), b.y - head * Math.sin(ang + 0.45));
  ctx.closePath();
  ctx.fill();
}

function drawShapes(ctx: CanvasRenderingContext2D, shapes: Shape[], img: HTMLImageElement, lw: number) {
  for (const s of shapes) {
    ctx.save();
    ctx.strokeStyle = s.color;
    ctx.fillStyle = s.color;
    ctx.lineWidth = lw;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    if (s.t === "rect") {
      const r = norm(s.a, s.b);
      ctx.strokeRect(r.x, r.y, r.w, r.h);
    } else if (s.t === "arrow") {
      drawArrow(ctx, s.a, s.b, lw);
    } else if (s.t === "marker") {
      ctx.globalAlpha = 0.4;
      ctx.lineWidth = lw * 5;
      ctx.beginPath();
      s.pts.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
      ctx.stroke();
    } else if (s.t === "blur") {
      const r = norm(s.a, s.b);
      if (r.w > 2 && r.h > 2) {
        const k = Math.max(6, Math.round(Math.min(r.w, r.h) / 12));
        const tmp = document.createElement("canvas");
        tmp.width = Math.max(1, Math.round(r.w / k));
        tmp.height = Math.max(1, Math.round(r.h / k));
        tmp.getContext("2d")!.drawImage(img, r.x, r.y, r.w, r.h, 0, 0, tmp.width, tmp.height);
        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(tmp, 0, 0, tmp.width, tmp.height, r.x, r.y, r.w, r.h);
      }
    } else if (s.t === "text") {
      ctx.font = `600 ${lw * 7}px "Segoe UI Variable", "Segoe UI", sans-serif`;
      ctx.textBaseline = "top";
      ctx.lineWidth = lw * 1.4;
      ctx.strokeStyle = s.color === "#ffffff" ? "#000" : "#fff";
      ctx.strokeText(s.text, s.a.x, s.a.y);
      ctx.fillText(s.text, s.a.x, s.a.y);
    } else if (s.t === "number") {
      const r = lw * 5.5;
      ctx.beginPath();
      ctx.arc(s.a.x, s.a.y, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = s.color === "#ffffff" ? "#000" : "#fff";
      ctx.font = `700 ${r * 1.2}px "Segoe UI", sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(s.n), s.a.x, s.a.y + r * 0.05);
    }
    ctx.restore();
  }
}

export default function Shot() {
  const shotCfg = useApp((s) => s.config?.screenshots);
  const [meta, setMeta] = useState<Meta | null>(null);
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [sel, setSel] = useState<Sel | null>(null);
  const [phase, setPhase] = useState<"select" | "edit">("select");
  const [tool, setTool] = useState<Tool>("arrow");
  const [color, setColor] = useState(COLORS[0]);
  const [shapes, setShapes] = useState<Shape[]>([]);
  const [draft, setDraft] = useState<Shape | null>(null);
  const [dragStart, setDragStart] = useState<Pt | null>(null);
  const [hoverWin, setHoverWin] = useState<Sel | null>(null);
  const [textAt, setTextAt] = useState<Pt | null>(null);
  const [busy, setBusy] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);

  const reset = () => {
    setSel(null);
    setShapes([]);
    setDraft(null);
    setPhase("select");
    setTextAt(null);
    setHoverWin(null);
  };

  const load = useCallback((m: Meta) => {
    reset();
    setMeta(m);
    const im = new Image();
    im.onload = () => {
      setImg(im);
      if (m.mode === "full") {
        setSel({ x: 0, y: 0, w: m.width, h: m.height });
        setPhase("edit");
      }
      api.windowReady();
    };
    if (inTauri) {
      invoke<ArrayBuffer>("shot_image").then((buf) => {
        im.src = URL.createObjectURL(new Blob([buf], { type: "image/png" }));
      });
    } else im.src = m.path;
  }, []);

  useEffect(() => {
    startStore();
    invoke<Meta | null>("shot_meta").then((m) => m && load(m));
    const un = on<Meta>("shot://open", load);
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const cancel = () => {
    reset();
    setImg(null);
    invoke("shot_cancel");
  };

  const k = meta ? meta.width / window.innerWidth : 1;
  const lw = Math.max(3, Math.round(3 * k));
  const toImg = (e: React.PointerEvent | React.MouseEvent): Pt => ({ x: e.clientX * k, y: e.clientY * k });

  useEffect(() => {
    const c = canvas.current;
    if (!c || !img || !meta) return;
    c.width = meta.width;
    c.height = meta.height;
    const ctx = c.getContext("2d")!;
    ctx.drawImage(img, 0, 0);
    const all = draft ? [...shapes, draft] : shapes;
    if (sel) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(sel.x, sel.y, sel.w, sel.h);
      ctx.clip();
      drawShapes(ctx, all, img, lw);
      ctx.restore();
    }
    ctx.save();
    ctx.fillStyle = "rgba(0,0,0,0.45)";
    ctx.beginPath();
    ctx.rect(0, 0, meta.width, meta.height);
    const r = sel ?? hoverWin;
    if (r) ctx.rect(r.x + r.w, r.y, -r.w, r.h);
    ctx.fill("evenodd");
    ctx.restore();
    if (r) {
      ctx.save();
      ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue("--accent") || "#7c5cff";
      ctx.lineWidth = Math.max(2, k * 1.5);
      ctx.setLineDash(sel ? [] : [10 * k, 6 * k]);
      ctx.strokeRect(r.x, r.y, r.w, r.h);
      ctx.restore();
    }
  }, [img, meta, sel, hoverWin, shapes, draft, lw, k]);

  const down = (e: React.PointerEvent) => {
    if (!meta || e.button !== 0) return;
    const p = toImg(e);
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
    if (phase === "select") {
      setDragStart(p);
      return;
    }
    if (!sel) return;
    if (tool === "text") {
      setTextAt(p);
      return;
    }
    if (tool === "number") {
      const n = shapes.filter((s) => s.t === "number").length + 1;
      setShapes([...shapes, { t: "number", a: p, n, color }]);
      return;
    }
    if (tool === "marker") setDraft({ t: "marker", pts: [p], color });
    else setDraft({ t: tool, a: p, b: p, color });
  };

  const move = (e: React.PointerEvent) => {
    if (!meta) return;
    const p = toImg(e);
    if (phase === "select") {
      if (dragStart) setSel(norm(dragStart, p));
      else {
        const w = meta.windows.find(([x, y, ww, hh]) => p.x >= x && p.y >= y && p.x <= x + ww && p.y <= y + hh);
        setHoverWin(w ? { x: Math.max(0, w[0]), y: Math.max(0, w[1]), w: Math.min(w[2], meta.width), h: Math.min(w[3], meta.height) } : null);
      }
      return;
    }
    if (!draft) return;
    if (draft.t === "marker") setDraft({ ...draft, pts: [...draft.pts, p] });
    else if ("b" in draft) setDraft({ ...draft, b: p });
  };

  const up = (e: React.PointerEvent) => {
    if (phase === "select") {
      if (!dragStart) return;
      const p = toImg(e);
      const r = norm(dragStart, p);
      setDragStart(null);
      if (r.w < 6 || r.h < 6) {
        setSel(hoverWin ?? { x: 0, y: 0, w: meta!.width, h: meta!.height });
      } else setSel(r);
      setHoverWin(null);
      setPhase("edit");
      return;
    }
    if (draft) {
      setShapes([...shapes, draft]);
      setDraft(null);
    }
  };

  const finish = async (action: "copy" | "save" | "upload") => {
    if (!img || !sel || !meta) return;
    setBusy(true);
    const out = document.createElement("canvas");
    out.width = Math.max(1, Math.round(sel.w));
    out.height = Math.max(1, Math.round(sel.h));
    const ctx = out.getContext("2d")!;
    ctx.drawImage(img, sel.x, sel.y, sel.w, sel.h, 0, 0, sel.w, sel.h);
    ctx.translate(-sel.x, -sel.y);
    drawShapes(ctx, shapes, img, lw);
    const data = out.toDataURL("image/png");
    try {
      await invoke("shot_finish", { pngBase64: data, action });
      reset();
      setImg(null);
    } catch (e) {
      alert(String(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if (textAt) return;
      if (e.key === "Escape") cancel();
      if (e.ctrlKey && e.code === "KeyZ") setShapes((s) => s.slice(0, -1));
      if (e.key === "Enter" && phase === "edit") finish("copy");
      if (e.ctrlKey && e.code === "KeyC" && phase === "edit") finish("copy");
      if (e.ctrlKey && e.code === "KeyS" && phase === "edit") (e.preventDefault(), finish("save"));
    };
    window.addEventListener("keydown", kd);
    return () => window.removeEventListener("keydown", kd);
  });

  if (!meta || !img) return null;
  const canUpload = !!shotCfg?.upload_server && !!shotCfg?.upload_dir;
  const bar = sel && phase === "edit" ? { left: Math.min(Math.max(8, sel.x / k), window.innerWidth - 640), top: (sel.y + sel.h) / k + 64 > window.innerHeight ? Math.max(8, sel.y / k - 56) : (sel.y + sel.h) / k + 10 } : null;

  if (meta?.mode === "pick" && img) return <ColorPick img={img} meta={meta} onCancel={cancel} />;
  return (
    <div className="shot-stage" onContextMenu={(e) => (e.preventDefault(), cancel())}>
      <canvas ref={canvas} className="shot-canvas" onPointerDown={down} onPointerMove={move} onPointerUp={up} style={{ cursor: phase === "select" ? "crosshair" : tool === "text" ? "text" : "crosshair" }} />
      {phase === "select" && (
        <motion.div className="shot-hint glass" initial={{ opacity: 0, y: -10 }} animate={{ opacity: 1, y: 0 }}>
          Выдели область · клик — окно под курсором · Esc — отмена
        </motion.div>
      )}
      {textAt && (
        <input
          className="shot-text"
          autoFocus
          style={{ left: textAt.x / k, top: textAt.y / k, color, fontSize: (lw * 7) / k }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              const v = (e.target as HTMLInputElement).value;
              if (v) setShapes([...shapes, { t: "text", a: textAt, text: v, color }]);
              setTextAt(null);
            }
            if (e.key === "Escape") setTextAt(null);
          }}
          onBlur={(e) => {
            const v = e.target.value;
            if (v) setShapes([...shapes, { t: "text", a: textAt, text: v, color }]);
            setTextAt(null);
          }}
        />
      )}
      <AnimatePresence>
        {bar && (
          <motion.div className="shot-bar glass" style={bar} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
            {TOOLS.map((t) => (
              <button key={t.id} className={"sb" + (tool === t.id ? " on" : "")} title={t.name} onClick={() => setTool(t.id)}>
                <L name={t.icon} size={17} />
              </button>
            ))}
            <span className="sb-sep" />
            {COLORS.map((c) => (
              <button key={c} className={"sb-color" + (color === c ? " on" : "")} style={{ background: c }} onClick={() => setColor(c)} />
            ))}
            <span className="sb-sep" />
            <button className="sb" title="Отменить (Ctrl+Z)" onClick={() => setShapes((s) => s.slice(0, -1))} disabled={!shapes.length}>
              <L name="Undo2" size={17} />
            </button>
            <button className="sb" title="Выделить заново" onClick={() => (setSel(null), setShapes([]), setPhase("select"))}>
              <L name="Scissors" size={17} />
            </button>
            <span className="sb-sep" />
            <button className="sb" title="Сохранить в файл (Ctrl+S)" onClick={() => finish("save")} disabled={busy}>
              <L name="Save" size={17} />
            </button>
            {canUpload && (
              <button className="sb" title="Загрузить на сервер и положить ссылку в буфер" onClick={() => finish("upload")} disabled={busy}>
                <L name="Upload" size={17} />
              </button>
            )}
            <button className="sb" title="Отмена (Esc)" onClick={cancel}>
              <L name="X" size={17} />
            </button>
            <button className="btn small primary" onClick={() => finish("copy")} disabled={busy}>
              {busy ? <span className="spin"><L name="RefreshCw" size={14} /></span> : <L name="Check" size={14} />} Готово
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function ColorPick({ img, meta, onCancel }: { img: HTMLImageElement; meta: Meta; onCancel: () => void }) {
  const base = useRef<HTMLCanvasElement>(null);
  const loupe = useRef<HTMLCanvasElement>(null);
  const [pt, setPt] = useState<{ x: number; y: number; cx: number; cy: number } | null>(null);
  const [hex, setHex] = useState("#000000");
  const data = useRef<ImageData | null>(null);
  const k = meta.width / window.innerWidth;
  useEffect(() => {
    const c = base.current;
    if (!c) return;
    c.width = meta.width;
    c.height = meta.height;
    const ctx = c.getContext("2d", { willReadFrequently: true })!;
    ctx.drawImage(img, 0, 0);
    data.current = ctx.getImageData(0, 0, meta.width, meta.height);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onCancel();
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [img, meta, onCancel]);
  const pixel = (x: number, y: number) => {
    const d = data.current;
    if (!d) return [0, 0, 0];
    const i = (Math.max(0, Math.min(meta.height - 1, y)) * meta.width + Math.max(0, Math.min(meta.width - 1, x))) * 4;
    return [d.data[i], d.data[i + 1], d.data[i + 2]];
  };
  useEffect(() => {
    const c = loupe.current;
    if (!c || !pt) return;
    const n = 11;
    const z = 12;
    c.width = n * z;
    c.height = n * z;
    const ctx = c.getContext("2d")!;
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(base.current!, pt.x - (n >> 1), pt.y - (n >> 1), n, n, 0, 0, n * z, n * z);
    ctx.strokeStyle = "rgba(255,255,255,.9)";
    ctx.lineWidth = 2;
    ctx.strokeRect((n >> 1) * z, (n >> 1) * z, z, z);
    const [r, g, b] = pixel(pt.x, pt.y);
    setHex("#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join(""));
  }, [pt]);
  const move = (e: React.PointerEvent) => setPt({ x: Math.round(e.clientX * k), y: Math.round(e.clientY * k), cx: e.clientX, cy: e.clientY });
  const pick = () => invoke("shot_pick", { hex }).catch(() => {});
  const lx = pt ? (pt.cx + 170 > window.innerWidth ? pt.cx - 160 : pt.cx + 24) : 0;
  const ly = pt ? (pt.cy + 190 > window.innerHeight ? pt.cy - 180 : pt.cy + 24) : 0;
  return (
    <div className="shot-stage" style={{ cursor: "crosshair" }} onPointerMove={move} onClick={pick} onContextMenu={(e) => (e.preventDefault(), onCancel())}>
      <canvas ref={base} style={{ position: "fixed", inset: 0, width: "100vw", height: "100vh" }} />
      {pt && (
        <div className="pick-loupe glass" style={{ left: lx, top: ly }}>
          <canvas ref={loupe} style={{ width: 132, height: 132, borderRadius: 10, display: "block" }} />
          <div className="row" style={{ gap: 8, marginTop: 6 }}>
            <span style={{ width: 18, height: 18, borderRadius: 5, background: hex, border: "1px solid var(--line)" }} />
            <b className="num">{hex.toUpperCase()}</b>
          </div>
          <div className="dim" style={{ fontSize: 11 }}>Клик — скопировать, Esc — отмена</div>
        </div>
      )}
      {!pt && (
        <div className="shot-hint glass" style={{ position: "fixed", top: 20, left: "50%", transform: "translateX(-50%)", padding: "8px 14px", borderRadius: 12 }}>
          <L name="Pipette" size={15} /> Наведи на любой пиксель и кликни
        </div>
      )}
    </div>
  );
}
