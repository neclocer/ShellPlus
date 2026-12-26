import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { api, inTauri, on } from "../lib/ipc";
import { startStore, useApp } from "../lib/store";
import { hexToRgb } from "../lib/theme";
import { WeScene } from "./WeScene";
import { ModHost } from "../components/ModHost";
import { Visualizer } from "../components/Visualizer";
import { fresh, spectrum, useSpectrum } from "../lib/spectrum";

const HEAD = `precision mediump float;
uniform float u_time; uniform vec2 u_res; uniform vec2 u_mouse; uniform vec3 u_accent; uniform float u_beat;`;

export const SHADERS: Record<string, { name: string; src: string }> = {
  waves: {
    name: "Волны",
    src: `${HEAD}
void main(){
  vec2 uv = gl_FragCoord.xy / u_res;
  vec2 m = u_mouse / u_res;
  float t = u_time * 0.12;
  float w = 0.0;
  for (int i = 0; i < 5; i++) {
    float fi = float(i);
    w += sin(uv.x * (3.0 + fi) + t * (1.0 + fi * 0.35) + sin(uv.y * 2.0 + t + fi)) * 0.12 / (1.0 + fi * 0.4);
  }
  float d = smoothstep(0.0, 0.02, abs(uv.y - 0.5 - w - (m.y - 0.5) * 0.08));
  vec3 base = mix(vec3(0.03, 0.03, 0.07), u_accent * 0.35, uv.y + w);
  vec3 col = base + u_accent * (1.0 - d) * (0.55 + u_beat * 0.4);
  col += 0.08 * u_accent * exp(-8.0 * distance(uv, m));
  gl_FragColor = vec4(col, 1.0);
}`,
  },
  aurora: {
    name: "Сияние",
    src: `${HEAD}
float h(vec2 p){ return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5); }
float n(vec2 p){ vec2 i = floor(p), f = fract(p); f = f*f*(3.0-2.0*f);
  return mix(mix(h(i), h(i+vec2(1,0)), f.x), mix(h(i+vec2(0,1)), h(i+vec2(1,1)), f.x), f.y); }
void main(){
  vec2 uv = gl_FragCoord.xy / u_res;
  float t = u_time * 0.05;
  float a = 0.0;
  for (int i = 0; i < 4; i++) { float fi = float(i);
    a += n(vec2(uv.x * (2.0 + fi) + t * (1.0 + fi), fi + t)) / (1.0 + fi); }
  float band = smoothstep(0.25, 0.9, uv.y + a * 0.35 - 0.2) * smoothstep(1.2, 0.5, uv.y + a * 0.2);
  vec3 col = vec3(0.02, 0.02, 0.05) + band * mix(u_accent, vec3(0.2, 0.9, 0.7), uv.x) * (0.7 + u_beat * 0.3);
  gl_FragColor = vec4(col, 1.0);
}`,
  },
  particles: {
    name: "Частицы",
    src: `${HEAD}
float h(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main(){
  vec2 uv = gl_FragCoord.xy / u_res.y;
  vec3 col = vec3(0.025, 0.025, 0.05);
  for (int l = 0; l < 3; l++) {
    float fl = float(l);
    vec2 g = uv * (8.0 + fl * 6.0) + vec2(u_time * (0.05 + fl * 0.03), fl * 7.1);
    vec2 id = floor(g); vec2 f = fract(g) - 0.5;
    vec2 off = vec2(h(id), h(id + 3.1)) - 0.5;
    float d = length(f - off * 0.7);
    float tw = 0.5 + 0.5 * sin(u_time * (1.0 + h(id) * 3.0) + h(id) * 6.28);
    col += u_accent * smoothstep(0.08, 0.0, d) * tw * (0.5 / (1.0 + fl)) * (1.0 + u_beat);
  }
  vec2 m = u_mouse / u_res.y;
  col += u_accent * 0.06 / (0.02 + distance(uv, m));
  gl_FragColor = vec4(col, 1.0);
}`,
  },
  grid: {
    name: "Сетка",
    src: `${HEAD}
void main(){
  vec2 uv = (gl_FragCoord.xy - 0.5 * u_res) / u_res.y;
  vec3 col = mix(vec3(0.02, 0.0, 0.06), u_accent * 0.25, smoothstep(-0.1, 0.5, uv.y));
  if (uv.y < -0.05) {
    float z = 0.3 / (-uv.y);
    vec2 g = vec2(uv.x * z, z + u_time * 0.6);
    vec2 f = abs(fract(g) - 0.5);
    float line = smoothstep(0.03 * z, 0.0, min(f.x, f.y) - 0.47 + 0.03 * z);
    col += u_accent * line * exp(-0.08 * z) * (1.0 + u_beat * 0.5);
  } else {
    float sun = smoothstep(0.26, 0.25, length(uv - vec2(0.0, 0.18)));
    float stripes = step(0.5, fract((uv.y - 0.18) * 30.0 - u_time * 0.3)) + step(0.2, uv.y);
    col += mix(vec3(1.0, 0.4, 0.6), vec3(1.0, 0.85, 0.3), (uv.y + 0.1) * 2.0) * sun * min(stripes, 1.0);
  }
  gl_FragColor = vec4(col, 1.0);
}`,
  },
};

function ShaderCanvas({ src, fps, paused }: { src: string; fps: number; paused: boolean }) {
  useSpectrum("wallpaper", !paused);
  const ref = useRef<HTMLCanvasElement>(null);
  const mouse = useRef({ x: 0, y: 0 });
  const accent = useApp((s) => s.config?.general.accent ?? "#7c5cff");
  const playing = useApp((s) => !!s.media?.playing);
  const react = useApp((s) => !!s.config?.wallpaper.react_to_music);
  useEffect(() => {
    const un = on<{ x: number; y: number }>("wallpaper://mouse", (m) => {
      const dpr = window.devicePixelRatio || 1;
      mouse.current = { x: m.x / dpr, y: m.y / dpr };
    });
    return () => {
      un.then((f) => f());
    };
  }, []);
  useEffect(() => {
    const c = ref.current;
    if (!c || paused) return;
    const gl = c.getContext("webgl", { antialias: false, powerPreference: "low-power" });
    if (!gl) return;
    const scale = 0.5;
    const resize = () => {
      c.width = Math.round(innerWidth * scale);
      c.height = Math.round(innerHeight * scale);
      gl.viewport(0, 0, c.width, c.height);
    };
    resize();
    const sh = (type: number, s: string) => {
      const o = gl.createShader(type)!;
      gl.shaderSource(o, s);
      gl.compileShader(o);
      if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) api.log("warn", "шейдер: " + gl.getShaderInfoLog(o));
      return o;
    };
    const prog = gl.createProgram()!;
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, "attribute vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }"));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, src));
    gl.linkProgram(prog);
    gl.useProgram(prog);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(prog, "p");
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    const u = (n: string) => gl.getUniformLocation(prog, n);
    const [r, g, b] = hexToRgb(accent);
    gl.uniform3f(u("u_accent"), r / 255, g / 255, b / 255);
    let raf = 0;
    let last = 0;
    const t0 = performance.now();
    const frame = (ts: number) => {
      raf = requestAnimationFrame(frame);
      if (ts - last < 1000 / fps) return;
      last = ts;
      const t = (ts - t0) / 1000;
      gl.uniform1f(u("u_time"), t);
      gl.uniform2f(u("u_res"), c.width, c.height);
      gl.uniform2f(u("u_mouse"), mouse.current.x * scale, (innerHeight - mouse.current.y) * scale);
      gl.uniform1f(u("u_beat"), react && playing ? (fresh() ? Math.min(1, spectrum.bass * 1.4 + spectrum.level * 0.3) : 0.5 + 0.5 * Math.sin(t * 7.5) ** 8) : 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    raf = requestAnimationFrame(frame);
    window.addEventListener("resize", resize);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", resize);
    };
  }, [src, fps, paused, accent, playing, react]);
  return <canvas ref={ref} style={{ position: "fixed", inset: 0, width: "100vw", height: "100vh" }} />;
}

export default function Wallpaper() {
  const wp = useApp((s) => s.config?.wallpaper);
  const [paused, setPaused] = useState(false);
  const video = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    startStore({ media: true }).then(() => api.windowReady());
    const un = on<{ pause: boolean }>("wallpaper://pause", (p) => setPaused(p.pause));
    return () => {
      un.then((f) => f());
    };
  }, []);
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    if (paused) v.pause();
    else v.play().catch(() => {});
  }, [paused, wp?.path]);
  if (!wp) return null;
  const url = wp.path ? (inTauri ? convertFileSrc(wp.path) : wp.path) : "";
  return (
    <div style={{ position: "fixed", inset: 0, background: "#05050a" }}>
      <ModHost target="wallpaper" />
      {wp.kind === "video" && url && (
        <video ref={video} src={url} autoPlay loop muted={wp.mute} playsInline disablePictureInPicture style={{ width: "100%", height: "100%", objectFit: "cover" }} />
      )}
      {wp.kind === "image" && url && <img src={url} alt="" style={{ width: "100%", height: "100%", objectFit: "cover" }} />}
      {wp.kind === "html" && url && !paused && <iframe src={url} title="обои" style={{ border: "none", width: "100%", height: "100%" }} sandbox="allow-scripts" />}
      {wp.kind === "scene" && wp.path && (
        <WeScene
          dir={wp.path}
          values={{ ...Object.fromEntries(Object.entries(wp.we?.properties ?? {}).map(([k, p]) => [k, p.value])), ...(wp.we?.values ?? {}) }}
          fps={wp.fps || 30}
          paused={paused}
          react={wp.react_to_music}
        />
      )}
      {wp.kind === "visualizer" && <VisualizerWall style={wp.visualizer_style ?? "circle"} bg={wp.visualizer_bg ?? "cover"} fps={wp.fps || 30} paused={paused} />}
      {wp.kind === "shader" && <ShaderCanvas src={(SHADERS[wp.shader] ?? SHADERS.waves).src} fps={wp.fps || 30} paused={paused} />}
      {!url && wp.kind !== "shader" && wp.kind !== "scene" && wp.kind !== "visualizer" && <ShaderCanvas src={SHADERS.waves.src} fps={wp.fps || 30} paused={paused} />}
    </div>
  );
}

function VisualizerWall({ style, bg, fps, paused }: { style: string; bg: string; fps: number; paused: boolean }) {
  const media = useApp((s) => s.media);
  const accent = useApp((s) => s.config?.general.accent ?? "#7c5cff");
  const back =
    bg === "accent"
      ? `radial-gradient(circle at 50% 40%, ${accent}55, #05050a 70%)`
      : bg === "dark"
        ? "#05050a"
        : "radial-gradient(circle at 50% 40%, #1b1530, #05050a 75%)";
  return (
    <div style={{ position: "fixed", inset: 0, background: back }}>
      <Visualizer who="wallpaper" style={style} bars={64} fps={Math.min(60, fps)} active={!paused} cover={bg === "cover" ? media?.cover : null} />
      {media?.available && (
        <div style={{ position: "fixed", left: 48, bottom: 56, display: "flex", alignItems: "center", gap: 16, color: "#fff", textShadow: "0 2px 12px rgba(0,0,0,.6)" }}>
          {media.cover && <img src={media.cover} alt="" style={{ width: 72, height: 72, borderRadius: 14, objectFit: "cover", boxShadow: "0 10px 30px rgba(0,0,0,.5)" }} />}
          <div>
            <div style={{ fontSize: 22, fontWeight: 650 }}>{media.title}</div>
            <div style={{ opacity: 0.7 }}>{media.artist}</div>
          </div>
        </div>
      )}
    </div>
  );
}
