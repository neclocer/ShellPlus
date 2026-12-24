// Моды ShellPlus: свои JavaScript-модули и связка с Windhawk.
// Свои моды меняют только поверхности ShellPlus (остров, док, виджеты, обои) и работают
// в ограниченной песочнице. В чужие программы Windows они не лезут.
import { invoke } from "./ipc";

export type ModTarget = "island" | "dock" | "widgets" | "wallpaper";
export const MOD_TARGETS: ModTarget[] = ["island", "dock", "widgets", "wallpaper"];
export const MOD_TARGET_NAMES: Record<ModTarget, string> = {
  island: "Остров",
  dock: "Док",
  widgets: "Виджеты",
  wallpaper: "Обои",
};
export const MOD_PERMISSIONS = ["music", "weather", "clipboard", "net"] as const;
export const MOD_PERMISSION_NAMES: Record<string, string> = {
  music: "музыка",
  weather: "погода",
  clipboard: "буфер обмена",
  net: "сеть",
};

export interface ModInfo {
  id: string;
  name: string;
  description: string;
  version: string;
  author: string;
  target: string;
  permissions: string[];
  enabled: boolean;
  valid: boolean;
  problem: string;
}

export interface ModForTarget {
  id: string;
  name: string;
  permissions: string[];
  settings: Record<string, unknown>;
  source: string;
}

export interface WindhawkStatus {
  installed: boolean;
  running: boolean;
  path: string;
  exe: string;
}

export interface WindhawkMod {
  id: string;
  name: string;
  description: string;
  version: string;
  author: string;
  enabled: boolean | null;
}

export const mods = {
  list: () => invoke<ModInfo[]>("mods_list"),
  get: (id: string) => invoke<{ info: ModInfo; source: string }>("mods_get", { id }),
  forTarget: (target: ModTarget) => invoke<ModForTarget[]>("mods_for_target", { target }),
  template: (target: ModTarget) => invoke<string>("mods_template", { target }),
  save: (id: string, source: string) => invoke<ModInfo>("mods_save", { id, source }),
  create: (target: ModTarget) => invoke<ModInfo>("mods_create", { target }),
  remove: (id: string) => invoke<void>("mods_delete", { id }),
  setEnabled: (id: string, on: boolean) => invoke<void>("mods_set_enabled", { id, on }),
  setSettings: (id: string, settings: Record<string, unknown>) => invoke<void>("mods_set_settings", { id, settings }),
  openDir: () => invoke<void>("mods_open_dir"),
};

export const windhawk = {
  status: () => invoke<WindhawkStatus>("windhawk_status"),
  mods: () => invoke<WindhawkMod[]>("windhawk_mods"),
  open: () => invoke<void>("windhawk_open"),
  site: () => invoke<void>("windhawk_site"),
};
