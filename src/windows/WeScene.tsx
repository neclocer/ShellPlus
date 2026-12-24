// Сцена из Wallpaper Engine, упрощённая ядром до слоёв (scene.shellplus.json).
// Рисуется WebGL: картинки, параллакс от мыши, частицы, реакция на звук и четыре
// встроенных эффекта WE, переписанные своими шейдерами: волны, рябь, течение, покачивание.
import { useEffect, useRef } from "react";
import { inTauri, invoke, on, api } from "../lib/ipc";

interface Effect {
  type: "waterwaves" | "waterripple" | "waterflow" | "shake";
  mask: string | null;
  extra: string | null;
  params: Record<string, number[]>;
  combos: Record<string, number>;
}
type Vis = boolean | { prop: string; eq?: string | null; default: boolean };
interface ImageLayer {
  kind: "image";
  name: string;
  src: string;
  x: number;
  y: number;
  w: number;
  h: number;
  sx: number;
  sy: number;
  angle: number;
  alpha: number;
  blend: "normal" | "additive";
  depth: [number, number];
  visible: Vis;
  audio: boolean;
  effects: Effect[];
}
interface ParticleLayer {
  kind: "particles";
  name: string;
  src: string;
  x: number;
  y: number;
  box: [number, number];
  rate: number;
  max: number;
  life: [number, number];
  size: [number, number];
  vmin: [number, number];
  vmax: [number, number];
  gravity: [number, number];
  color: number[];
  alpha: number;
  fade: [number, number];
  blend: "normal" | "additive";
  depth: [number, number];
  visible: Vis;
}
export interface SceneDesc {
  width: number;
  height: number;
  clear: number[];
  camera: [number, number];
  parallax: { enabled: boolean; amount: number; delay: number; mouse: number };
  layers: (ImageLayer | ParticleLayer)[];
  properties: Record<string, { type: string; value: unknown }>;
}

async function fileBytes(dir: string, rel: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("we_file", { path: `${dir}/${rel}` });
}

export function isVisible(v: Vis, values: Record<string, unknown>): boolean {
  if (typeof v === "boolean") return v;
  const cur = values[v.prop];
  if (cur === undefined) return v.default;
  if (v.eq != null) return String(cur) === String(v.eq);
  return cur === true || cur === "true" || cur === 1 || cur === "1";
}

const P = (e: Effect, k: string, d: number, i = 0) => e.params[k]?.[i] ?? d;

/** Фрагментный шейдер слоя с его эффектами. Сдвиги координат от волн, ряби и покачивания
 *  складываются, течение смешивает несколько выборок. */
function layerShader(effects: Effect[]): { src: string; samplers: string[] } {
  const samplers: string[] = [];
  const decl: string[] = [];
  const body: string[] = [];
  const flows: string[] = [];
  effects.forEach((e, i) => {
    const m = e.mask ? `u_m${i}` : null;
    const x = e.extra ? `u_x${i}` : null;
    if (m) {
      samplers.push(e.mask!);
      decl.push(`uniform sampler2D ${m};`);
    }
    if (x) {
      samplers.push(e.extra!);
      decl.push(`uniform sampler2D ${x};`);
    }
    const mask = m ? `texture2D(${m}, uv).r` : "1.0";
    if (e.type === "waterwaves") {
      const a = P(e, "direction", 0);
      body.push(`{ float mask = ${mask};
        vec2 dir = vec2(${(-Math.sin(a)).toFixed(5)}, ${Math.cos(a).toFixed(5)});
        float dist = u_time * ${P(e, "speed", 5).toFixed(4)} + dot(uv, dir) * ${P(e, "scale", 200).toFixed(4)};
        float v = sin(dist); float s = sign(v); v = pow(abs(v), ${Math.max(0.5, P(e, "exponent", 1)).toFixed(3)});
        float k = ${P(e, "strength", 0.1).toFixed(5)}; off += v * s * vec2(dir.y, -dir.x) * k * k * mask; }`);
    } else if (e.type === "waterripple" && x) {
      const as = P(e, "animationspeed", 0.15);
      const sc = P(e, "scale", 1);
      const ss = P(e, "scrollspeed", 0);
      const d = P(e, "scrolldirection", 0);
      body.push(`{ float mask = ${mask};
        vec2 scroll = vec2(${(-Math.sin(d)).toFixed(5)}, ${Math.cos(d).toFixed(5)}) * ${(ss * ss).toFixed(6)} * u_time;
        vec4 rc; rc.xy = uv + u_time * ${(as * as).toFixed(6)} + scroll; rc.zw = uv * 1.333 - u_time * ${(as * as).toFixed(6)} + scroll;
        rc *= ${sc.toFixed(4)}; rc.xz *= u_aspect; rc.yw *= ${P(e, "ratio", 1).toFixed(4)};
        vec3 n1 = texture2D(${x}, rc.xy).xyz * 2.0 - 1.0; vec3 n2 = texture2D(${x}, rc.zw).xyz * 2.0 - 1.0;
        vec3 n = normalize(vec3(n1.xy + n2.xy, n1.z)); float k = ${P(e, "ripplestrength", 0.1).toFixed(5)};
        off += n.xy * k * k * mask; }`);
    } else if (e.type === "shake" && m) {
      const bx = P(e, "bounds", 0, 0);
      const by = P(e, "bounds", 1, 1);
      const inv = 1 / (by - bx || 1);
      const dirMode = e.combos?.DIRECTION ?? 0;
      body.push(`{ vec2 fm = (texture2D(${m}, uv).rg - vec2(0.498)) * 2.0;
        float t = ${P(e, "speed", 1).toFixed(4)} * u_time;
        float o = sin(t) * 0.498 + 0.5; float base = step(0.0, cos(t));
        o = mix(1.0 - pow(1.0 - o, ${P(e, "friction", 1, 0).toFixed(3)}), pow(o, ${P(e, "friction", 1, 1).toFixed(3)}), base);
        o = clamp((o - ${bx.toFixed(4)}) * ${inv.toFixed(4)}, 0.0, 1.0);
        ${dirMode === 0 ? "o = o * 2.0 - 1.0;" : dirMode === 2 ? "o = o - 1.0;" : ""}
        o += u_audio * 0.5;
        float k = ${P(e, "strength", 0.1).toFixed(5)}; off += o * k * k * fm; }`);
    } else if (e.type === "waterflow" && m && x) {
      flows.push(`{ float ph = texture2D(${x}, uv * ${P(e, "phasescale", 2).toFixed(3)}).r;
        vec2 fm = (texture2D(${m}, uv).rg - vec2(0.498)) * 2.0; float amt = length(fm);
        float sp = ${P(e, "speed", 1).toFixed(4)};
        vec4 c = vec4(fract(u_time * sp), fract(u_time * sp + 0.5), fract(0.25 + u_time * sp), fract(0.75 + u_time * sp));
        float b1 = 2.0 * abs(c.x - 0.5); float b2 = 2.0 * abs(c.z - 0.5); c -= 0.5;
        vec4 o1 = fm.xyxy * ${(P(e, "strength", 1) * 0.1).toFixed(5)} * c.xxyy; vec4 o2 = fm.xyxy * ${(P(e, "strength", 1) * 0.1).toFixed(5)} * c.zzww;
        vec4 f1 = mix(texture2D(u_tex, uv2 + o1.xy), texture2D(u_tex, uv2 + o1.zw), b1);
        vec4 f2 = mix(texture2D(u_tex, uv2 + o2.xy), texture2D(u_tex, uv2 + o2.zw), b2);
        col = mix(col, mix(f1, f2, smoothstep(0.2, 0.8, ph)), clamp(amt, 0.0, 1.0)); }`);
    }
  });
  const src = `precision highp float;
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_time;
uniform float u_alpha;
uniform float u_aspect;
uniform float u_audio;
${decl.join("\n")}
void main() {
  vec2 uv = v_uv;
  vec2 off = vec2(0.0);
  ${body.join("\n  ")}
  vec2 uv2 = uv + off;
  vec4 col = texture2D(u_tex, uv2);
  ${flows.join("\n  ")}
  gl_FragColor = vec4(col.rgb, col.a * u_alpha);
}`;
  return { src, samplers };
}

const VERT = `attribute vec2 a_pos;
uniform vec2 u_center; uniform vec2 u_half; uniform float u_angle;
uniform vec2 u_view; uniform vec2 u_viewHalf;
varying vec2 v_uv;
void main() {
  vec2 p = (a_pos - 0.5) * 2.0 * u_half;
  float c = cos(u_angle), s = sin(u_angle);
  p = vec2(p.x * c - p.y * s, p.x * s + p.y * c) + u_center;
  gl_Position = vec4((p - u_view) / u_viewHalf, 0.0, 1.0);
  v_uv = vec2(a_pos.x, 1.0 - a_pos.y);
}`;

const PARTICLE_FRAG = `precision mediump float;
varying vec2 v_uv; uniform sampler2D u_tex; uniform vec4 u_color;
void main() { vec4 c = texture2D(u_tex, v_uv); gl_FragColor = vec4(c.rgb * u_color.rgb, c.a * u_color.a); }`;

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  age: number;
  life: number;
  size: number;
}

export function WeScene({ dir, values, fps, paused, react }: { dir: string; values: Record<string, unknown>; fps: number; paused: boolean; react: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const live = useRef({ values, fps, paused, react });
  live.current = { values, fps, paused, react };
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas || !inTauri) return;
    let stop = false;
    let raf = 0;
    const unl: Promise<() => void>[] = [];
    const stopFns: (() => void)[] = [];
    const mouse = { x: 0, y: 0, sx: 0, sy: 0 };
    const audio = { level: 0, bass: 0 };
    unl.push(
      on<{ x: number; y: number }>("wallpaper://mouse", (m) => {
        const dpr = window.devicePixelRatio || 1;
        mouse.x = (m.x / dpr / innerWidth) * 2 - 1;
        mouse.y = (m.y / dpr / innerHeight) * 2 - 1;
      }),
    );
    unl.push(on<{ level: number; bass: number }>("audio://level", (a) => Object.assign(audio, a)));
    (async () => {
      const desc: SceneDesc = JSON.parse(new TextDecoder().decode(await fileBytes(dir, "scene.shellplus.json")));
      const gl = canvas.getContext("webgl", { alpha: false, antialias: false, powerPreference: "low-power", premultipliedAlpha: false });
      if (!gl || stop) return;
      const maxTex = gl.getParameter(gl.MAX_TEXTURE_SIZE) as number;
      {
        const dbg = gl.getExtension("WEBGL_debug_renderer_info");
        const gpu = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
        api.log("info", `сцена WE: видеокарта ${gpu}, макс. текстура ${maxTex}, текстурных блоков ${gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS)}`);
      }
      const texCache = new Map<string, { t: WebGLTexture; w: number; h: number }>();
      const loadTex = async (rel: string, repeat: boolean) => {
        const key = rel + (repeat ? "#r" : "");
        const c = texCache.get(key);
        if (c) return c;
        const blob = new Blob([await fileBytes(dir, rel)]);
        let bmp = await createImageBitmap(blob);
        if (bmp.width > maxTex || bmp.height > maxTex) {
          api.log("info", `сцена WE: текстура ${rel} ${bmp.width}x${bmp.height} больше ${maxTex}, уменьшаю`);
          const k = maxTex / Math.max(bmp.width, bmp.height);
          bmp = await createImageBitmap(blob, { resizeWidth: Math.floor(bmp.width * k), resizeHeight: Math.floor(bmp.height * k), resizeQuality: "high" });
        }
        const t = gl.createTexture()!;
        gl.bindTexture(gl.TEXTURE_2D, t);
        gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
        const pot = (n: number) => (n & (n - 1)) === 0;
        const wrap = repeat && pot(bmp.width) && pot(bmp.height) ? gl.REPEAT : gl.CLAMP_TO_EDGE;
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        const r = { t, w: bmp.width, h: bmp.height };
        bmp.close();
        texCache.set(key, r);
        return r;
      };
      const compile = (type: number, src: string) => {
        const s = gl.createShader(type)!;
        gl.shaderSource(s, src);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) api.log("warn", "сцена WE, шейдер: " + gl.getShaderInfoLog(s));
        return s;
      };
      const vs = compile(gl.VERTEX_SHADER, VERT);
      const program = (frag: string) => {
        const p = gl.createProgram()!;
        gl.attachShader(p, vs);
        gl.attachShader(p, compile(gl.FRAGMENT_SHADER, frag));
        gl.bindAttribLocation(p, 0, "a_pos");
        gl.linkProgram(p);
        if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
          api.log("warn", "сцена WE: " + gl.getProgramInfoLog(p));
          return null;
        }
        return p;
      };
      const quad = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, quad);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 1]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      const maxUnits = Math.min(16, gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS) as number);

      // Готовим слои: текстуры, шейдер с эффектами (эффекты сверх лимита текстур отбрасываем).
      type Ready =
        | { l: ImageLayer; prog: WebGLProgram; tex: { t: WebGLTexture; w: number; h: number }; extra: WebGLTexture[] }
        | { l: ParticleLayer; prog: WebGLProgram; tex: { t: WebGLTexture; w: number; h: number }; parts: Particle[]; acc: number };
      const ready: Ready[] = [];
      const pprog = program(PARTICLE_FRAG);
      for (const l of desc.layers) {
        try {
          if (l.kind === "image") {
            let effects = l.effects ?? [];
            while (effects.reduce((n, e) => n + (e.mask ? 1 : 0) + (e.extra ? 1 : 0), 1) > maxUnits) effects = effects.slice(0, -1);
            const sh = layerShader(effects);
            const prog = program(sh.src) ?? program(layerShader([]).src);
            if (!prog) continue;
            const tex = await loadTex(l.src, false);
            const extra: WebGLTexture[] = [];
            for (const e of effects) {
              if (e.mask) extra.push((await loadTex(e.mask, false)).t);
              if (e.extra) extra.push((await loadTex(e.extra, true)).t);
            }
            ready.push({ l, prog, tex, extra });
          } else if (pprog) {
            ready.push({ l, prog: pprog, tex: await loadTex(l.src, false), parts: [], acc: 0 });
          }
        } catch (e) {
          api.log("warn", `сцена WE, слой ${l.name}: ${e}`);
        }
        if (stop) return;
      }
      const uni = new Map<WebGLProgram, Map<string, WebGLUniformLocation | null>>();
      const U = (p: WebGLProgram, n: string) => {
        let m = uni.get(p);
        if (!m) uni.set(p, (m = new Map()));
        if (!m.has(n)) m.set(n, gl.getUniformLocation(p, n));
        return m.get(n)!;
      };
      const resize = () => {
        const dpr = Math.min(window.devicePixelRatio || 1, 2);
        canvas.width = Math.round(innerWidth * dpr);
        canvas.height = Math.round(innerHeight * dpr);
        gl.viewport(0, 0, canvas.width, canvas.height);
      };
      resize();
      window.addEventListener("resize", resize);
      const t0 = performance.now();
      let last = 0;
      let prev = t0;
      const rnd = (a: number, b: number) => a + Math.random() * (b - a);
      const frame = (ts: number) => {
        raf = requestAnimationFrame(frame);
        const { values, fps, paused, react } = live.current;
        if (paused || ts - last < 1000 / (fps || 30)) return;
        last = ts;
        const dt = Math.min(0.1, (ts - prev) / 1000);
        prev = ts;
        const time = (ts - t0) / 1000;
        // Вид: сцена заполняет экран целиком (как «заполнить» в WE), с учётом камеры сцены.
        const aspect = canvas.width / canvas.height;
        const sa = desc.width / desc.height;
        const vh = aspect > sa ? [desc.width / 2, desc.width / 2 / aspect] : [(desc.height / 2) * aspect, desc.height / 2];
        // Камеру сцены не сдвигаем: в 2D-сценах WE её смещение не меняет кадр так, как можно подумать, и даёт пустые полосы.
        const view = [desc.width / 2, desc.height / 2];
        // Параллакс: плавно догоняем мышь.
        const k = Math.min(1, dt / Math.max(0.02, desc.parallax.delay));
        mouse.sx += (mouse.x - mouse.sx) * k;
        mouse.sy += (mouse.y - mouse.sy) * k;
        const pa = desc.parallax.enabled ? desc.parallax.amount * desc.parallax.mouse * desc.width * 0.04 : 0;
        const bass = react ? audio.bass : 0;
        const c = desc.clear ?? [0, 0, 0];
        gl.clearColor(c[0] ?? 0, c[1] ?? 0, c[2] ?? 0, 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.enable(gl.BLEND);
        for (const r of ready) {
          const l = r.l;
          if (!isVisible(l.visible, values)) continue;
          const px = -mouse.sx * pa * (l.depth?.[0] ?? 1);
          const py = mouse.sy * pa * (l.depth?.[1] ?? 1);
          if (l.blend === "additive") gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
          else gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
          gl.useProgram(r.prog);
          gl.uniform2f(U(r.prog, "u_view"), view[0], view[1]);
          gl.uniform2f(U(r.prog, "u_viewHalf"), vh[0], vh[1]);
          if ("extra" in r) {
            const il = r.l as ImageLayer;
            const pulse = il.audio ? 1 + bass * 0.05 : 1;
            gl.uniform2f(U(r.prog, "u_center"), il.x + px, il.y + py);
            gl.uniform2f(U(r.prog, "u_half"), (il.w * il.sx * pulse) / 2, (il.h * il.sy * pulse) / 2);
            gl.uniform1f(U(r.prog, "u_angle"), il.angle || 0);
            gl.uniform1f(U(r.prog, "u_time"), time);
            gl.uniform1f(U(r.prog, "u_alpha"), il.alpha ?? 1);
            gl.uniform1f(U(r.prog, "u_aspect"), r.tex.w / r.tex.h);
            gl.uniform1f(U(r.prog, "u_audio"), bass);
            gl.activeTexture(gl.TEXTURE0);
            gl.bindTexture(gl.TEXTURE_2D, r.tex.t);
            gl.uniform1i(U(r.prog, "u_tex"), 0);
            let unit = 1;
            const fx = il.effects ?? [];
            let ti = 0;
            fx.forEach((e, i) => {
              for (const [has, name] of [[!!e.mask, `u_m${i}`], [!!e.extra, `u_x${i}`]] as const) {
                if (!has) continue;
                const t = r.extra[ti++];
                if (!t) return;
                gl.activeTexture(gl.TEXTURE0 + unit);
                gl.bindTexture(gl.TEXTURE_2D, t);
                gl.uniform1i(U(r.prog, name), unit);
                unit++;
              }
            });
            gl.drawArrays(gl.TRIANGLES, 0, 6);
          } else {
            const pl = r.l as ParticleLayer;
            // Рождаем и двигаем частицы.
            r.acc += pl.rate * dt * (1 + bass);
            while (r.acc >= 1 && r.parts.length < pl.max) {
              r.acc -= 1;
              r.parts.push({
                x: pl.x + rnd(-pl.box[0], pl.box[0]),
                y: pl.y + rnd(-pl.box[1], pl.box[1]),
                vx: rnd(pl.vmin[0], pl.vmax[0]),
                vy: rnd(pl.vmin[1], pl.vmax[1]),
                age: 0,
                life: rnd(pl.life[0], pl.life[1]),
                size: rnd(pl.size[0], pl.size[1]),
              });
            }
            if (r.acc > 1) r.acc = 1;
            gl.activeTexture(gl.TEXTURE0);
            gl.bindTexture(gl.TEXTURE_2D, r.tex.t);
            gl.uniform1i(U(r.prog, "u_tex"), 0);
            gl.uniform1f(U(r.prog, "u_angle"), 0);
            const col = pl.color ?? [255, 255, 255];
            r.parts = r.parts.filter((p) => (p.age += dt) < p.life);
            for (const p of r.parts) {
              p.vx += pl.gravity[0] * dt;
              p.vy += pl.gravity[1] * dt;
              p.x += p.vx * dt;
              p.y += p.vy * dt;
              const f = p.age / p.life;
              const a = Math.min(1, f / Math.max(0.01, pl.fade[0]), (1 - f) / Math.max(0.01, 1 - pl.fade[1]));
              gl.uniform2f(U(r.prog, "u_center"), p.x + px, p.y + py);
              gl.uniform2f(U(r.prog, "u_half"), p.size / 2, p.size / 2);
              gl.uniform4f(U(r.prog, "u_color"), (col[0] ?? 255) / 255, (col[1] ?? 255) / 255, (col[2] ?? 255) / 255, Math.max(0, a) * pl.alpha);
              gl.drawArrays(gl.TRIANGLES, 0, 6);
            }
          }
        }
      };
      raf = requestAnimationFrame(frame);
      api.log("info", `сцена WE: слоёв ${ready.length} из ${desc.layers.length}`);
      const cleanup = () => {
        window.removeEventListener("resize", resize);
        for (const t of texCache.values()) gl.deleteTexture(t.t);
      };
      if (stop) cleanup();
      else stopFns.push(cleanup);
    })().catch((e) => api.log("warn", "сцена WE: " + String(e)));
    return () => {
      stop = true;
      cancelAnimationFrame(raf);
      stopFns.forEach((f) => f());
      unl.forEach((u) => u.then((f) => f()));
    };
  }, [dir]);
  return <canvas ref={ref} style={{ position: "fixed", inset: 0, width: "100vw", height: "100vh", display: "block" }} />;
}
