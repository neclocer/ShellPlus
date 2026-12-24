import { create } from "zustand";
import { api, on } from "./ipc";
import type { Config, IslandNotify, MediaState, SectionName, Weather, Wheel } from "./types";

interface AppStore {
  config: Config | null;
  wheels: Wheel[];
  media: MediaState | null;
  weather: Weather | null;
  coverAccent: string | null;
  fullscreen: { busy: boolean; game: boolean };
  setSection: <K extends SectionName>(name: K, value: Config[K]) => Promise<void>;
  patchSection: <K extends SectionName>(name: K, patch: Partial<Config[K]>) => Promise<void>;
}

export const useApp = create<AppStore>((set, get) => ({
  config: null,
  wheels: [],
  media: null,
  weather: null,
  coverAccent: null,
  fullscreen: { busy: false, game: false },
  setSection: async (name, value) => {
    const cfg = get().config;
    if (cfg) set({ config: { ...cfg, [name]: value } });
    await api.setSection(name, value);
  },
  patchSection: async (name, patch) => {
    const cfg = get().config;
    if (!cfg) return;
    const value = { ...cfg[name], ...patch } as Config[typeof name];
    set({ config: { ...cfg, [name]: value } });
    await api.setSection(name, value);
  },
}));

let started = false;

/** Подписка окна на общие события ядра. Вызывается один раз на окно. */
export async function startStore(opts: { media?: boolean; weather?: boolean; wheels?: boolean } = {}) {
  if (started) return;
  started = true;
  const config = await api.getConfig();
  useApp.setState({ config });
  on<Config>("config://changed", (c) => useApp.setState({ config: c }));
  on<{ busy: boolean; game: boolean }>("system://fullscreen", (fs) => useApp.setState({ fullscreen: fs }));
  if (opts.wheels) {
    useApp.setState({ wheels: (await api.listWheels()) ?? [] });
    on<Wheel[]>("wheels://changed", (w) => useApp.setState({ wheels: w }));
  }
  if (opts.media) {
    useApp.setState({ media: await api.media() });
    on<MediaState>("media://state", (m) => useApp.setState({ media: m }));
  }
  if (opts.weather) {
    useApp.setState({ weather: await api.weather() });
    on<Weather>("weather://update", (w) => useApp.setState({ weather: w }));
  }
}

/** Позиция трека «сейчас» с учётом того, что он играет. */
export function livePosition(m: MediaState | null, now = Date.now()): number {
  if (!m) return 0;
  const p = m.playing ? m.position_ms + (now - m.updated_at) : m.position_ms;
  return Math.max(0, m.duration_ms > 0 ? Math.min(p, m.duration_ms) : p);
}

export type { IslandNotify };
