
export type Action =
  | { type: "none" }
  | { type: "launch"; path: string; args?: string; admin?: boolean }
  | { type: "open"; path: string }
  | { type: "url"; url: string }
  | { type: "hotkey"; keys: string }
  | { type: "text"; text: string }
  | { type: "script"; shell: "powershell" | "cmd" | "bat"; code: string; hidden?: boolean }
  | { type: "server_command"; server: string; command: string; show_output?: boolean }
  | { type: "builtin"; name: string; arg?: string }
  | { type: "chain"; steps: ChainStep[] }
  | { type: "submenu" };

export type ActionType = Action["type"];

export interface ChainStep {
  action: Action;
  delay_ms: number;
}

export interface WheelItem {
  id: string;
  label: string;
  icon: string;
  color?: string;
  action: Action;
  children?: WheelItem[];
  ui?: { x: number; y: number };
}

export interface Wheel {
  version: number;
  id: string;
  name: string;
  hotkey: string;
  apps: string[];
  color?: string;
  items: WheelItem[];
  loose?: WheelItem[];
  ui?: { x: number; y: number };
  order?: number;
  [extra: string]: unknown;
}

export interface MediaState {
  available: boolean;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  position_ms: number;
  duration_ms: number;
  updated_at: number;
  cover: string | null;
  track_key: string;
}

export interface LyricLine {
  t: number;
  text: string;
}

export interface Lyrics {
  synced: LyricLine[];
  plain: string | null;
  found: boolean;
}

export interface Weather {
  city: string;
  temp: number;
  feels: number;
  code: number;
  is_day: boolean;
  wind: number;
  wind_dir: number;
  humidity: number;
  pressure: number;
  hourly: { time: string; temp: number; code: number }[];
  daily: { date: string; min: number; max: number; code: number }[];
  updated_at: number;
}

export interface Place {
  name: string;
  country: string;
  admin: string;
  lat: number;
  lon: number;
}

export interface GridBlock {
  id: string;
  kind: string;
  x: number;
  y: number;
  w: number;
  h: number;
  [k: string]: unknown;
}

export interface PinnedApp {
  label: string;
  path: string;
  icon?: string;
  args?: string;
}

export interface ServerEntry {
  id: string;
  name: string;
  host: string;
  port: number;
  user: string;
  auth: "password" | "key" | "agent";
  key_path?: string;
  secret_ref?: string;
  color?: string;
}

export interface Snippet {
  id: string;
  name: string;
  command: string;
  server?: string;
}

export interface Config {
  general: {
    theme: "system" | "light" | "dark" | "time";
    preset: "glass" | "graphite" | "neon";
    accent: string;
    accent_from_cover: boolean;
    blur: number;
    opacity: number;
    reduce_motion: "system" | "on" | "off";
    own_explorer?: boolean;
    autostart: boolean;
    font: string;
    light_from: string;
    dark_from: string;
    update_url?: string;
    auto_update_check?: boolean;
    hotkeys: Record<string, string>;
    dnd?: boolean;
    dnd_windows?: boolean;
    [k: string]: unknown;
  };
  island: {
    enabled: boolean;
    position: "center" | "left" | "right" | "bottom" | "custom";
    custom_x?: number;
    custom_y?: number;
    yield?: "off" | "ctrl" | "maximized";
    monitor: number;
    offset_y: number;
    offset_x: number;
    collapsed_width: number;
    collapsed_height: number;
    expanded_width: number;
    expanded_height: number;
    radius: number;
    hide_mode: "fullscreen" | "games" | "always" | "never";
    collapse_delay_ms: number;
    show: Record<"time" | "weather" | "music" | "timer" | "mascot" | "server", boolean>;
    tabs: string[];
    home: GridBlock[];
    pinned_apps: PinnedApp[];
    visualizer?: boolean;
    season?: "auto" | "off" | "newyear" | "winter" | "spring" | "summer" | "autumn";
    style?: "default" | "liquid" | "outline";
    [k: string]: unknown;
  };
  music: {
    enabled: boolean;
    lyrics: boolean;
    lyrics_overlay: boolean;
    lyrics_offset_ms: number;
    lyrics_position: "bottom-left" | "bottom-center" | "center";
    lyrics_size: number;
    track_cards: boolean;
    visualizer?: boolean;
    visualizer_style?: string;
    [k: string]: unknown;
  };
  weather: {
    enabled: boolean;
    city: string;
    lat: number;
    lon: number;
    units: "c" | "f";
    refresh_min: number;
    [k: string]: unknown;
  };
  servers: {
    list: ServerEntry[];
    snippets: Snippet[];
    editor: string;
    monitor_interval_s: number;
    [k: string]: unknown;
  };
  dock: {
    enabled: boolean;
    pinned: PinnedApp[];
    magnify: number;
    icon_size: number;
    autohide: boolean;
    hide_taskbar: boolean;
    mm_off?: boolean;
    show_running: boolean;
    show_start?: boolean;
    show_system?: boolean;
    show_seconds?: boolean;
    previews?: boolean;
    start_launcher?: boolean;
    [k: string]: unknown;
  };
  widgets: {
    enabled: boolean;
    edit: boolean;
    items: GridBlock[];
    note: string;
    style: "glass" | "dots";
    [k: string]: unknown;
  };
  wallpaper: {
    enabled: boolean;
    kind: "video" | "image" | "shader" | "html" | "scene" | "visualizer";
    visualizer_style?: string;
    visualizer_bg?: "cover" | "accent" | "dark";
    path: string;
    shader: string;
    we?: { title: string; properties: Record<string, WeProp>; values: Record<string, unknown>; skipped: Record<string, number>; layers: number } | null;
    fps: number;
    pause_fullscreen: boolean;
    pause_covered: boolean;
    pause_battery: boolean;
    react_to_music: boolean;
    mute: boolean;
    [k: string]: unknown;
  };
  clipboard: { enabled: boolean; max_items: number; save_images: boolean; [k: string]: unknown };
  screenshots: { folder: string; copy_on_done: boolean; upload_server: string; upload_dir: string; upload_url: string; [k: string]: unknown };
  mascot: {
    enabled: boolean;
    kind: "vrm" | "sprite";
    model: string;
    scale: number;
    walk_speed: number;
    climb_windows: boolean;
    peek: boolean;
    fps_active: number;
    fps_idle: number;
    [k: string]: unknown;
  };
  launcher: {
    search_url: string;
    max_results: number;
    show_windows?: boolean;
    [k: string]: unknown;
  };
  telegram: {
    enabled: boolean;
    chats: string;
    respect_mute: boolean;
    show_text: boolean;
    skip_when_focused: boolean;
    read_on_reply: boolean;
    lib_path: string;
    [k: string]: unknown;
  };
  mods: {
    enabled: string[];
    settings: Record<string, Record<string, unknown>>;
    [k: string]: unknown;
  };
}

export type SectionName = keyof Config;

export interface IslandNotify {
  kind: string;
  title: string;
  body?: string;
  icon?: string;
  tg_chat?: number;
}

export interface TgMsg {
  chat_id: number;
  id: number;
  chat: string;
  sender: string;
  text: string;
  at: number;
  out: boolean;
  private: boolean;
}

export interface TgStatus {
  state: string;
  hint: string;
  me: string;
  error: string;
  has_keys: boolean;
  lib: string;
}

export interface WeProp {
  type: string;
  text?: string;
  value: unknown;
  order?: number;
  options?: { label: string; value: string }[];
  min?: number;
  max?: number;
  step?: number;
}

export interface Profile {
  id: string;
  name: string;
  icon: string;
  color: string;
  hotkey: string;
  sections: string[];
  created: number;
  auto_apps?: string[];
  auto_time?: string;
  wallpaper_kind?: string;
  wallpaper_on?: boolean | null;
  theme?: string;
  accent?: string;
}

export interface Note {
  id: number;
  kind: string;
  title: string;
  body: string;
  icon?: string | null;
  at: number;
  read: boolean;
}

export interface LaunchEntry {
  kind: string;
  title: string;
  subtitle: string;
  target: string;
  aumid?: string | null;
  icon?: string | null;
  score: number;
}

export interface Stats {
  cpu: number;
  mem_used: number;
  mem_total: number;
  rx: number;
  tx: number;
  gpu?: number | null;
  cores?: number;
  disks?: { name: string; total: number; free: number }[] | null;
  battery?: number | null;
  on_battery?: boolean;
  uptime?: number;
}
