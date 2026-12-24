// Обёртки над вызовами ядра. Вне Tauri (обычный браузер, vite dev) возвращают
// демо-данные, чтобы интерфейс можно было смотреть и править без Windows.

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Action, Config, Lyrics, MediaState, Place, SectionName, Weather, Wheel } from "./types";
import { demoConfig, demoMedia, demoWeather, demoWheels } from "./demo";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function windowLabel(): string {
  if (!inTauri) {
    const q = new URLSearchParams(location.search).get("w");
    return q || "settings";
  }
  return getCurrentWindow().label;
}

const demoHandlers: Record<string, (args?: any) => unknown> = {
  get_config: () => demoConfig,
  list_wheels: () => demoWheels,
  media_get: () => demoMedia,
  weather_get: () => demoWeather,
  builtin_actions: () => [
    { id: "media_toggle", label: "Пауза / играть" },
    { id: "theme_toggle", label: "Сменить тему" },
    { id: "lock", label: "Заблокировать" },
  ],
  app_info: () => ({ version: "0.1.0-demo", config_dir: "%APPDATA%\\ShellPlus", windows: false }),
  lyrics_get: () => ({
    found: true,
    plain: null,
    synced: Array.from({ length: 40 }, (_, i) => ({ t: i * 4000, text: `Строка песни номер ${i + 1}` })),
  }),
  take_pending: () => null,
  save_wheel: (a) => a?.wheel,
};

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) {
    const h = demoHandlers[cmd];
    return (h ? h(args) : undefined) as T;
  }
  return tauriInvoke<T>(cmd, args);
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!inTauri) return () => {};
  return listen<T>(event, (e) => cb(e.payload));
}

export const api = {
  getConfig: () => invoke<Config>("get_config"),
  setSection: <K extends SectionName>(section: K, value: Config[K]) => invoke<void>("set_config_section", { section, value }),
  resetSection: (section: SectionName) => invoke<void>("reset_config_section", { section }),
  takePending: () => invoke<string | null>("take_pending"),
  listWheels: () => invoke<Wheel[]>("list_wheels"),
  saveWheel: (wheel: Wheel) => invoke<Wheel>("save_wheel", { wheel }),
  deleteWheel: (id: string) => invoke<void>("delete_wheel", { id }),
  importWheelText: (text: string) => invoke<Wheel>("import_wheel_text", { text }),
  importWheelFile: (path: string) => invoke<Wheel>("import_wheel_file", { path }),
  exportWheel: (id: string, path: string) => invoke<void>("export_wheel", { id, path }),
  runAction: (action: Action) => invoke<string>("run_action", { action }),
  wheelRun: (action: Action) => invoke<string>("wheel_run", { action }),
  wheelHide: () => invoke<void>("wheel_hide"),
  builtins: () => invoke<{ id: string; label: string }[]>("builtin_actions"),
  setHitRects: (rects: number[][]) => invoke<void>("set_hit_rects", { rects }),
  setPassthrough: (on: boolean) => invoke<void>("set_passthrough", { on }),
  openWindow: (kind: string, arg?: string) => invoke<void>("open_window", { kind, arg }),
  windowReady: () => invoke<void>("window_ready"),
  media: () => invoke<MediaState>("media_get"),
  mediaControl: (cmd: "toggle" | "play" | "pause" | "next" | "prev" | "seek", arg?: number) =>
    invoke<void>("media_control", { cmd, arg }),
  lyrics: (m: MediaState) =>
    invoke<Lyrics>("lyrics_get", { title: m.title, artist: m.artist, album: m.album, durationMs: m.duration_ms }),
  weather: () => invoke<Weather | null>("weather_get"),
  weatherRefresh: () => invoke<void>("weather_refresh"),
  geoSearch: (query: string) => invoke<Place[]>("geo_search", { query }),
  appInfo: () => invoke<{ version: string; config_dir: string; data_dir: string; windows: boolean }>("app_info"),
  openConfigDir: () => invoke<void>("open_config_dir"),
  quit: () => invoke<void>("quit_app"),
  log: (level: "info" | "warn" | "error", message: string) => invoke<void>("js_log", { level, message }),
  readImage: (path: string) => invoke<string>("read_image_data_url", { path }),
  foregroundApp: () => invoke<string | null>("foreground_app"),
  updateCheck: () => invoke<UpdateInfo>("update_check"),
  updateOpen: (url: string) => invoke<void>("update_open", { url }),
};

export interface UpdateInfo {
  current: string;
  latest: string;
  newer: boolean;
  url: string;
  notes: string;
  error: string;
}

/** Ошибки интерфейса пишем в лог ядра, чтобы их было видно в файле логов. */
export function installErrorLogging() {
  window.addEventListener("error", (e) => {
    api.log("error", `${e.message} @ ${e.filename}:${e.lineno}`).catch(() => {});
  });
  window.addEventListener("unhandledrejection", (e) => {
    api.log("error", `unhandled: ${String(e.reason)}`).catch(() => {});
  });
}
