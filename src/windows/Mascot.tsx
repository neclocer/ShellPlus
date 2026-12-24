// Маскот. Ядро двигает окно и присылает настроение (идёт, сидит, падает, танцует…),
// а здесь только анимация: 3D-модель VRM или нарисованный персонаж, если модели нет.
import { convertFileSrc } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useRef, useState } from "react";
import { api, inTauri, invoke, on } from "../lib/ipc";
import { useHitRects } from "../lib/hit";
import { startStore, useApp } from "../lib/store";
import "./mascot.css";

type Mood = "idle" | "walk" | "sit" | "fall" | "drag" | "peek" | "dance" | "sleep";
interface MState {
  mood: Mood;
  dir: number;
  on_window: boolean;
  edge: number;
}

const cmd = (c: string) => (inTauri ? invoke<void>("mascot_cmd", { cmd: c }).catch(() => {}) : Promise.resolve());

export default function Mascot() {
  const cfg = useApp((s) => s.config?.mascot);
  const media = useApp((s) => s.media);
  const [st, setSt] = useState<MState>({ mood: "idle", dir: 1, on_window: false, edge: 0 });
  const [menu, setMenu] = useState(false);
  const [bubble, setBubble] = useState<string | null>(null);
  const body = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const bubbleRef = useRef<HTMLDivElement>(null);
  useHitRects([body, menuRef, bubbleRef], 2);

  useEffect(() => {
    startStore({ media: true }).then(() => api.windowReady());
    const un = on<MState>("mascot://state", setSt);
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Новый трек — маскот говорит его название.
  const track = media?.available && media.title ? `${media.title}${media.artist ? " — " + media.artist : ""}` : "";
  const lastTrack = useRef("");
  useEffect(() => {
    if (!track || track === lastTrack.current) return;
    const first = lastTrack.current === "";
    lastTrack.current = track;
    if (first) return;
    setBubble("♪ " + track);
    const t = setTimeout(() => setBubble(null), 4500);
    return () => clearTimeout(t);
  }, [track]);

  // Перетаскивание: тянуть начинаем, только когда мышь сдвинулась; короткий клик — прыжок.
  const down = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    setMenu(false);
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
    down.current = { x: e.screenX, y: e.screenY, dragging: false };
  };
  const onMove = (e: React.PointerEvent) => {
    const d = down.current;
    if (!d || d.dragging) return;
    if (Math.hypot(e.screenX - d.x, e.screenY - d.y) > 4) {
      d.dragging = true;
      cmd("drag_start");
    }
  };
  const onUp = () => {
    const d = down.current;
    down.current = null;
    if (!d) return;
    if (d.dragging) cmd("drag_end");
    else {
      cmd("jump");
      if (st.mood === "sleep") setBubble("Я не сплю!");
      setTimeout(() => setBubble(null), 1800);
    }
  };

  if (!cfg) return null;
  const vrm = cfg.kind === "vrm" && cfg.model.toLowerCase().endsWith(".vrm");
  const img = cfg.kind === "sprite" && cfg.model ? (inTauri ? convertFileSrc(cfg.model) : cfg.model) : null;
  const playing = !!media?.playing;
  return (
    <div className="mascot-root">
      <AnimatePresence>
        {bubble && (
          <motion.div ref={bubbleRef} className="mascot-bubble glass" initial={{ opacity: 0, y: 8, scale: 0.9 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 4 }}>
            {bubble}
          </motion.div>
        )}
      </AnimatePresence>
      <AnimatePresence>
        {menu && (
          <motion.div ref={menuRef} className="mascot-menu glass" initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0 }}>
            <button onClick={() => { cmd("sit"); setMenu(false); }}>Посиди</button>
            <button onClick={() => { cmd("jump"); setMenu(false); }}>Прыгни</button>
            <button onClick={() => { api.openWindow("settings", "mascot"); setMenu(false); }}>Настройки…</button>
            <button onClick={() => useApp.getState().patchSection("mascot", { enabled: false })}>Убрать</button>
          </motion.div>
        )}
      </AnimatePresence>
      <div
        ref={body}
        className="mascot-body"
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu((m) => !m);
        }}
      >
        {vrm ? (
          <VrmView path={cfg.model} st={st} playing={playing} fpsActive={cfg.fps_active} fpsIdle={cfg.fps_idle} />
        ) : (
          <Blob st={st} playing={playing} img={img} />
        )}
      </div>
    </div>
  );
}

// ---------------- Нарисованный персонаж (без модели) ----------------

function Blob({ st, playing, img }: { st: MState; playing: boolean; img: string | null }) {
  const { mood, dir } = st;
  const [blink, setBlink] = useState(false);
  useEffect(() => {
    let t: ReturnType<typeof setTimeout>;
    const loop = () => {
      t = setTimeout(() => {
        setBlink(true);
        setTimeout(() => setBlink(false), 140);
        loop();
      }, 2500 + Math.random() * 3000);
    };
    loop();
    return () => clearTimeout(t);
  }, []);
  const anim =
    mood === "walk" || mood === "peek"
      ? { y: [0, -6, 0], rotate: [-4, 4, -4], transition: { duration: 0.45, repeat: Infinity } }
      : mood === "dance" || (playing && mood === "idle")
        ? { y: [0, -10, 0], rotate: [-8, 8, -8], scaleY: [1, 0.92, 1], transition: { duration: 0.5, repeat: Infinity } }
        : mood === "fall" || mood === "drag"
          ? { rotate: [-10, 10, -10], scaleY: 1.08, transition: { duration: 0.3, repeat: Infinity } }
          : mood === "sit" || mood === "sleep"
            ? { y: 8, scaleY: [0.86, 0.84, 0.86], transition: { duration: 3, repeat: Infinity } }
            : { scaleY: [1, 0.97, 1], transition: { duration: 2.6, repeat: Infinity } };
  const eyesClosed = blink || mood === "sleep";
  return (
    <motion.div className="mascot-blob" style={{ scaleX: dir < 0 ? -1 : 1 }} animate={anim}>
      {img ? (
        <img src={img} alt="" draggable={false} />
      ) : (
        <svg viewBox="0 0 120 130" width="100%" height="100%">
          <defs>
            <radialGradient id="mb" cx="40%" cy="35%" r="70%">
              <stop offset="0%" stopColor="color-mix(in srgb, var(--accent) 45%, white)" />
              <stop offset="100%" stopColor="var(--accent)" />
            </radialGradient>
          </defs>
          <ellipse cx="60" cy="124" rx="34" ry="5" fill="rgba(0,0,0,.25)" />
          {mood !== "sit" && mood !== "sleep" && (
            <>
              <rect x="40" y="104" width="12" height="18" rx="6" fill="var(--accent)" />
              <rect x="68" y="104" width="12" height="18" rx="6" fill="var(--accent)" />
            </>
          )}
          <path d="M60 18c30 0 46 24 46 52s-14 42-46 42S14 98 14 70 30 18 60 18z" fill="url(#mb)" />
          {mood === "fall" || mood === "drag" || mood === "dance" ? (
            <>
              <path d="M16 64 Q4 44 10 30" stroke="var(--accent)" strokeWidth="8" strokeLinecap="round" fill="none" />
              <path d="M104 64 Q116 44 110 30" stroke="var(--accent)" strokeWidth="8" strokeLinecap="round" fill="none" />
            </>
          ) : (
            <>
              <path d="M16 70 Q8 84 14 94" stroke="var(--accent)" strokeWidth="8" strokeLinecap="round" fill="none" />
              <path d="M104 70 Q112 84 106 94" stroke="var(--accent)" strokeWidth="8" strokeLinecap="round" fill="none" />
            </>
          )}
          {eyesClosed ? (
            <>
              <path d="M46 58 q6 5 12 0" stroke="#1b1530" strokeWidth="3" fill="none" strokeLinecap="round" />
              <path d="M70 58 q6 5 12 0" stroke="#1b1530" strokeWidth="3" fill="none" strokeLinecap="round" />
            </>
          ) : (
            <>
              <ellipse cx="52" cy="58" rx="6" ry="8" fill="#1b1530" />
              <ellipse cx="76" cy="58" rx="6" ry="8" fill="#1b1530" />
              <circle cx="54" cy="55" r="2" fill="#fff" />
              <circle cx="78" cy="55" r="2" fill="#fff" />
            </>
          )}
          {mood === "fall" || mood === "drag" ? (
            <ellipse cx="64" cy="78" rx="6" ry="7" fill="#1b1530" />
          ) : (
            <path d="M56 76 q8 7 16 0" stroke="#1b1530" strokeWidth="3" fill="none" strokeLinecap="round" />
          )}
          <circle cx="40" cy="72" r="5" fill="rgba(255,120,160,.45)" />
          <circle cx="88" cy="72" r="5" fill="rgba(255,120,160,.45)" />
          {mood === "sleep" && (
            <text x="92" y="26" fontSize="16" fill="var(--text)" opacity=".8">z</text>
          )}
        </svg>
      )}
    </motion.div>
  );
}

// ---------------- 3D-модель VRM ----------------

function VrmView({ path, st, playing, fpsActive, fpsIdle }: { path: string; st: MState; playing: boolean; fpsActive: number; fpsIdle: number }) {
  const host = useRef<HTMLDivElement>(null);
  const live = useRef({ st, playing, fpsActive, fpsIdle });
  live.current = { st, playing, fpsActive, fpsIdle };
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let stop = false;
    let cleanup = () => {};
    (async () => {
      const THREE = await import("three");
      const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
      const { VRMLoaderPlugin, VRMUtils } = await import("@pixiv/three-vrm");
      if (stop) return;
      const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, powerPreference: "low-power" });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
      renderer.setClearColor(0x000000, 0);
      el.appendChild(renderer.domElement);
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 20);
      camera.position.set(0, 0.82, 3.3);
      camera.lookAt(0, 0.82, 0);
      scene.add(new THREE.AmbientLight(0xffffff, 1.6));
      const sun = new THREE.DirectionalLight(0xffffff, 1.8);
      sun.position.set(1, 2, 2);
      scene.add(sun);
      const resize = () => {
        const w = el.clientWidth || 1;
        const h = el.clientHeight || 1;
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
      };
      resize();
      const loader = new GLTFLoader();
      loader.register((p) => new VRMLoaderPlugin(p));
      let gltf;
      try {
        gltf = await loader.loadAsync(inTauri ? convertFileSrc(path) : path);
      } catch (e) {
        setErr("Не удалось открыть модель: " + String(e));
        api.log("warn", "маскот: " + String(e));
        renderer.dispose();
        renderer.domElement.remove();
        return;
      }
      if (stop) return;
      const vrm = gltf.userData.vrm;
      VRMUtils.removeUnnecessaryVertices(gltf.scene);
      VRMUtils.combineSkeletons(gltf.scene);
      VRMUtils.rotateVRM0(vrm);
      scene.add(vrm.scene);
      const bone = (n: string) => vrm.humanoid.getNormalizedBoneNode(n);
      const clock = new THREE.Clock();
      let t = 0;
      let nextBlink = 2;
      let yaw = 0;
      let raf = 0;
      let last = 0;
      const frame = (ts: number) => {
        raf = requestAnimationFrame(frame);
        const { st, playing, fpsActive, fpsIdle } = live.current;
        const active = st.mood !== "idle" && st.mood !== "sit" && st.mood !== "sleep";
        if (ts - last < 1000 / (active || playing ? fpsActive || 30 : fpsIdle || 10)) return;
        last = ts;
        const dt = Math.min(clock.getDelta(), 0.1);
        t += dt;
        vrm.humanoid.resetNormalizedPose();
        const set = (n: string, x = 0, y = 0, z = 0) => {
          const b = bone(n);
          if (b) b.rotation.set(x, y, z);
        };
        const hips = bone("hips");
        const mood = st.mood === "idle" && playing ? "dance" : st.mood;
        // Руки по умолчанию опущены.
        set("leftUpperArm", 0, 0, -1.2);
        set("rightUpperArm", 0, 0, 1.2);
        set("spine", Math.sin(t * 2) * 0.02);
        if (mood === "walk" || mood === "peek") {
          const s = Math.sin(t * 9);
          set("leftUpperLeg", s * 0.5);
          set("rightUpperLeg", -s * 0.5);
          set("leftLowerLeg", Math.max(0, -s) * 0.6);
          set("rightLowerLeg", Math.max(0, s) * 0.6);
          set("leftUpperArm", -s * 0.4, 0, -1.2);
          set("rightUpperArm", s * 0.4, 0, 1.2);
          if (hips) hips.position.y += Math.abs(Math.cos(t * 9)) * 0.02;
        } else if (mood === "sit" || mood === "sleep") {
          set("leftUpperLeg", -1.45);
          set("rightUpperLeg", -1.45);
          set("leftLowerLeg", st.on_window ? 1.3 : 1.5);
          set("rightLowerLeg", st.on_window ? 1.3 : 1.5);
          set("leftUpperArm", 0, 0, -1.3);
          set("rightUpperArm", 0, 0, 1.3);
          if (hips) hips.position.y -= 0.42;
          if (mood === "sleep") set("head", 0.35, 0, 0.15);
        } else if (mood === "fall" || mood === "drag") {
          const s = Math.sin(t * 14);
          set("leftUpperArm", 0, 0, 0.5 + s * 0.15);
          set("rightUpperArm", 0, 0, -0.5 - s * 0.15);
          set("leftUpperLeg", s * 0.3);
          set("rightUpperLeg", -s * 0.3);
          set("leftLowerLeg", 0.5);
          set("rightLowerLeg", 0.5);
        } else if (mood === "dance") {
          const b = Math.sin(t * 7.5);
          set("hips", 0, 0, b * 0.08);
          set("spine", 0, 0, -b * 0.1);
          set("head", Math.abs(b) * 0.12, 0, b * 0.1);
          set("leftUpperArm", 0, 0, b > 0 ? 0.6 : -0.9);
          set("rightUpperArm", 0, 0, b > 0 ? 0.9 : -0.6);
          set("leftLowerArm", 0, b > 0 ? 0.8 : 0.2, 0);
          set("rightLowerArm", 0, b > 0 ? -0.2 : -0.8, 0);
          if (hips) hips.position.y += Math.abs(b) * 0.03;
        } else {
          set("head", Math.sin(t * 0.7) * 0.05, Math.sin(t * 0.4) * 0.15, 0);
        }
        // Поворот к направлению движения; выглядывая — лицом к экрану.
        const want = mood === "peek" ? 0 : st.mood === "walk" ? st.dir * 1.1 : st.dir * 0.35;
        yaw += (want - yaw) * Math.min(1, dt * 6);
        vrm.scene.rotation.y = (vrm.meta?.metaVersion === "0" ? Math.PI : 0) + yaw;
        // Моргание.
        const em = vrm.expressionManager;
        if (em) {
          nextBlink -= dt;
          let blink = 0;
          if (nextBlink < 0.15) blink = 1 - Math.abs(nextBlink - 0.075) / 0.075;
          if (nextBlink < 0) nextBlink = 2 + Math.random() * 3;
          em.setValue("blink", mood === "sleep" ? 1 : Math.max(0, blink));
          em.setValue("happy", mood === "dance" ? 0.6 : 0);
          em.setValue("surprised", mood === "fall" || mood === "drag" ? 0.7 : 0);
        }
        vrm.update(dt);
        renderer.render(scene, camera);
      };
      raf = requestAnimationFrame(frame);
      const ro = new ResizeObserver(resize);
      ro.observe(el);
      cleanup = () => {
        cancelAnimationFrame(raf);
        ro.disconnect();
        VRMUtils.deepDispose(vrm.scene);
        renderer.dispose();
        renderer.domElement.remove();
      };
    })();
    return () => {
      stop = true;
      cleanup();
    };
  }, [path]);
  return (
    <div ref={host} className="mascot-vrm">
      {err && <div className="mascot-err glass">{err}</div>}
    </div>
  );
}
