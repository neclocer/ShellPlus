import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useRef, useState } from "react";
import { L } from "../components/Icon";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { startStore } from "../lib/store";
import "./filewheel.css";

const ACTIONS: { id: string; label: string; icon: string }[] = [
  { id: "jpg", label: "JPG", icon: "Image" },
  { id: "png", label: "PNG", icon: "Image" },
  { id: "webp", label: "WebP", icon: "Image" },
  { id: "compress", label: "Сжать", icon: "Layers" },
  { id: "nobg", label: "Убрать фон", icon: "WandSparkles" },
  { id: "zip", label: "ZIP", icon: "FolderDown" },
  { id: "square", label: "Квадрат", icon: "Crop" },
  { id: "copy", label: "В буфер", icon: "Copy" },
  { id: "path", label: "Путь", icon: "Type" },
  { id: "lockers", label: "Кто держит", icon: "ScanEye" },
];

const R_IN = 70;
const R_OUT = 230;

function sectorAt(x: number, y: number): number | null {
  const cx = window.innerWidth / 2;
  const cy = window.innerHeight / 2;
  const dx = x - cx;
  const dy = y - cy;
  const d = Math.hypot(dx, dy);
  if (d < R_IN || d > R_OUT + 20) return null;
  const n = ACTIONS.length;
  const a = (Math.atan2(dy, dx) + Math.PI / 2 + Math.PI * 2 + Math.PI / n) % (Math.PI * 2);
  return Math.floor((a / (Math.PI * 2)) * n) % n;
}

function arc(i: number, n: number) {
  const a0 = (i / n) * Math.PI * 2 - Math.PI / 2 - Math.PI / n;
  const a1 = a0 + (Math.PI * 2) / n;
  const c = 260;
  const p = (r: number, a: number) => `${c + r * Math.cos(a)} ${c + r * Math.sin(a)}`;
  return `M ${p(R_IN, a0)} L ${p(R_OUT, a0)} A ${R_OUT} ${R_OUT} 0 0 1 ${p(R_OUT, a1)} L ${p(R_IN, a1)} A ${R_IN} ${R_IN} 0 0 0 ${p(R_IN, a0)} Z`;
}

export default function FileWheel() {
  const [open, setOpen] = useState(!inTauri);
  const [hover, setHover] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const dropped = useRef(false);

  useEffect(() => {
    startStore().then(() => api.windowReady());
    const a = on("filewheel://open", () => {
      dropped.current = false;
      setHover(null);
      setBusy(false);
      setOpen(true);
    });
    const b = on("filewheel://close", () => setOpen(false));
    const c = on("filewheel://released", () => {
      if (!dropped.current) invoke("filewheel_hide").catch(() => {});
    });
    const esc = (e: KeyboardEvent) => e.key === "Escape" && invoke("filewheel_hide");
    window.addEventListener("keydown", esc);
    return () => {
      a.then((f) => f());
      b.then((f) => f());
      c.then((f) => f());
      window.removeEventListener("keydown", esc);
    };
  }, []);

  useEffect(() => {
    if (!inTauri) return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      const dpr = window.devicePixelRatio || 1;
      if (e.payload.type === "over" || e.payload.type === "enter") {
        setHover(sectorAt(e.payload.position.x / dpr, e.payload.position.y / dpr));
      } else if (e.payload.type === "leave") {
        setHover(null);
      } else if (e.payload.type === "drop") {
        dropped.current = true;
        const i = sectorAt(e.payload.position.x / dpr, e.payload.position.y / dpr);
        if (i === null) return invoke("filewheel_hide");
        setBusy(true);
        invoke("file_action", { action: ACTIONS[i].id, paths: e.payload.paths }).catch((x) => api.log("warn", String(x)));
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  const n = ACTIONS.length;
  return (
    <div className="fw-stage">
      <AnimatePresence>
        {open && (
          <motion.div className="fw" initial={{ scale: 0.6, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} exit={{ scale: 0.8, opacity: 0 }} transition={{ type: "spring", stiffness: 520, damping: 30 }}>
            <svg width={520} height={520} viewBox="0 0 520 520">
              {ACTIONS.map((a, i) => (
                <path key={a.id} d={arc(i, n)} className={"fw-sector" + (hover === i ? " on" : "")} />
              ))}
            </svg>
            {ACTIONS.map((a, i) => {
              const ang = (i / n) * Math.PI * 2 - Math.PI / 2;
              const r = (R_IN + R_OUT) / 2;
              return (
                <div key={a.id} className={"fw-label" + (hover === i ? " on" : "")} style={{ left: 260 + r * Math.cos(ang), top: 260 + r * Math.sin(ang) }}>
                  <L name={a.icon} size={22} />
                  <span>{a.label}</span>
                </div>
              );
            })}
            <div className="fw-center">
              <L name={busy ? "Loader2" : "Folder"} size={28} />
              <span>{busy ? "Делаю…" : hover !== null ? ACTIONS[hover].label : "Отпусти на действии"}</span>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
