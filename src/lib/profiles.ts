import { useEffect, useState } from "react";
import { inTauri, invoke, on } from "./ipc";
import type { Profile } from "./types";

const demo: Profile[] = [
  { id: "p-rabota", name: "Работа", icon: "Briefcase", color: "#38bdf8", hotkey: "", sections: ["general", "widgets", "wallpaper"], created: 1 },
  { id: "p-igri", name: "Игры", icon: "Gamepad2", color: "#f43f5e", hotkey: "Ctrl+Alt+G", sections: ["dock", "widgets", "wallpaper"], created: 2 },
  { id: "p-muzika", name: "Музыка", icon: "Music", color: "#a855f7", hotkey: "", sections: ["music", "wallpaper"], created: 3 },
];

export const profilesApi = {
  list: () => (inTauri ? invoke<{ list: Profile[]; active: string }>("profiles_list") : Promise.resolve({ list: demo, active: "p-muzika" })),
  save: (p: { id?: string; name: string; icon?: string; color?: string; sections: string[] }) => invoke<Profile>("profile_save", { id: p.id ?? null, name: p.name, icon: p.icon ?? null, color: p.color ?? null, sections: p.sections }),
  apply: (id: string) => invoke<string>("profile_apply", { id }),
  remove: (id: string) => invoke<void>("profile_delete", { id }),
  meta: (id: string, m: { name?: string; icon?: string; color?: string; hotkey?: string; autoApps?: string[]; autoTime?: string }) =>
    invoke<void>("profile_set_meta", { id, name: m.name ?? null, icon: m.icon ?? null, color: m.color ?? null, hotkey: m.hotkey ?? null, autoApps: m.autoApps ?? null, autoTime: m.autoTime ?? null }),
  starters: () => invoke<Profile[]>("profile_starters"),
  exportTo: (id: string, path: string) => invoke<void>("profile_export", { id, path }),
  importFrom: (path: string) => invoke<Profile>("profile_import", { path }),
};

export function useProfiles() {
  const [list, setList] = useState<Profile[]>([]);
  const [active, setActive] = useState("");
  const reload = () => profilesApi.list().then((r) => (setList(r.list), setActive(r.active))).catch(() => {});
  useEffect(() => {
    reload();
    const a = on<Profile[]>("profiles://changed", (l) => setList(l));
    const b = on<string>("profiles://active", setActive);
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  }, []);
  return { list, active, reload, setActive };
}
