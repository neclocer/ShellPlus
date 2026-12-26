import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { motion } from "framer-motion";
import { useState } from "react";
import { L } from "../../components/Icon";
import { HotkeyInput, SettingRow, Seg, Toggle, toast, useConfirm } from "../../components/ui";
import { inTauri, invoke } from "../../lib/ipc";
import { profilesApi, useProfiles } from "../../lib/profiles";
import type { Profile } from "../../lib/types";
import { Head, useSection } from "./sections";

const SECTION_NAMES: Record<string, string> = {
  general: "Тема и цвета",
  island: "Остров",
  music: "Музыка",
  dock: "Док",
  widgets: "Виджеты",
  wallpaper: "Обои",
  mascot: "Маскот",
};

const ICONS = ["Layers", "Briefcase", "Gamepad2", "Music", "Moon", "Sun", "Code", "Film", "Coffee", "Sparkles", "Heart", "Zap"];
const COLORS = ["#7c5cff", "#38bdf8", "#22c55e", "#f59e0b", "#f43f5e", "#a855f7", "#14b8a6", "#e5e7eb"];

export function ProfilesSettings() {
  const { list, active, reload, setActive } = useProfiles();
  const [name, setName] = useState("");
  const [icon, setIcon] = useState("Layers");
  const [color, setColor] = useState(COLORS[0]);
  const [secs, setSecs] = useState<string[]>(Object.keys(SECTION_NAMES));
  const [editing, setEditing] = useState<string | null>(null);
  const { ask: confirm, node: confirmNode } = useConfirm();

  const create = () =>
    profilesApi
      .save({ name, icon, color, sections: secs })
      .then(() => (setName(""), reload(), toast("Профиль сохранён")))
      .catch((e) => toast(String(e), "err"));

  const apply = (p: Profile) => {
    setActive(p.id);
    profilesApi.apply(p.id).catch((e) => toast(String(e), "err"));
  };

  const importFile = async () => {
    if (!inTauri) return;
    const p = await openDialog({ filters: [{ name: "Профиль ShellPlus", extensions: ["shellprofile", "toml"] }] });
    if (typeof p === "string") profilesApi.importFrom(p).then(() => (reload(), toast("Профиль добавлен"))).catch((e) => toast(String(e), "err"));
  };

  return (
    <div>
      {confirmNode}
      <Head title="Профили" sub="Набор настроек рабочего стола в один клик: обои, тема, остров, док, виджеты и музыка вместе. Переключаются из острова, из поиска (Alt+Space), колесом или своим хоткеем." />
      {list.length === 0 && (
        <div className="tile" style={{ padding: 16, display: "flex", gap: 12, alignItems: "center", marginBottom: 12 }}>
          <L name="Sparkles" size={22} />
          <div className="grow">
            <div style={{ fontWeight: 600 }}>Начни с готовых</div>
            <div className="dim" style={{ fontSize: 12.5 }}>«Работа» без обоев и с виджетами, «Игры» без дока и виджетов, «Музыка» с визуализатором на обоях. Все три сделаны из твоих текущих настроек.</div>
          </div>
          <button className="btn primary" onClick={() => profilesApi.starters().then(reload).catch((e) => toast(String(e), "err"))}>Создать три</button>
        </div>
      )}
      <div className="profile-grid">
        {list.map((p) => (
          <motion.div key={p.id} layout className={"tile profile-card" + (p.id === active ? " on" : "")}>
            <div className="row" style={{ gap: 10 }}>
              <span className="profile-ic" style={{ background: p.color || "var(--accent)" }}><L name={p.icon || "Layers"} size={20} /></span>
              <div className="grow" style={{ minWidth: 0 }}>
                <div className="ellipsis" style={{ fontWeight: 650 }}>{p.name}</div>
                <div className="dim" style={{ fontSize: 11.5 }}>
                  {p.id === active ? "Включён сейчас" : p.hotkey ? `Хоткей ${p.hotkey}` : "Без хоткея"}
                  {(p.auto_apps?.length ?? 0) > 0 && ` · сам с ${p.auto_apps!.join(", ")}`}
                  {p.auto_time && ` · сам в ${p.auto_time}`}
                </div>
              </div>
            </div>
            <div className="profile-secs">{p.sections.map((s) => <span key={s}>{SECTION_NAMES[s] ?? s}</span>)}</div>
            <div className="row" style={{ gap: 6, marginTop: 4 }}>
              <button className="btn small primary" onClick={() => apply(p)}><L name="Check" size={14} /> Включить</button>
              <button className="btn small" title="Записать в профиль текущие настройки" onClick={() => profilesApi.save({ id: p.id, name: p.name, icon: p.icon, color: p.color, sections: p.sections }).then(() => toast("Обновлено из текущих настроек")).catch((e) => toast(String(e), "err"))}>
                <L name="Save" size={14} />
              </button>
              <button className="btn small" title="Название, значок, хоткей" onClick={() => setEditing(editing === p.id ? null : p.id)}><L name="Pencil" size={14} /></button>
              <button className="btn small" title="Сохранить в файл" onClick={async () => {
                if (!inTauri) return;
                const path = await saveDialog({ defaultPath: p.name + ".shellprofile" });
                if (path) profilesApi.exportTo(p.id, path).then(() => toast("Файл сохранён")).catch((e) => toast(String(e), "err"));
              }}><L name="Upload" size={14} /></button>
              <button className="btn small danger" title="Удалить" onClick={async () => (await confirm(`Удалить профиль «${p.name}»?`)) && profilesApi.remove(p.id).then(reload)}><L name="Trash2" size={14} /></button>
            </div>
            {editing === p.id && <ProfileMeta p={p} onDone={() => (setEditing(null), reload())} />}
          </motion.div>
        ))}
      </div>
      <div className="group-title">Новый профиль из текущих настроек</div>
      <SettingRow title="Название">
        <input className="input" style={{ width: 260 }} value={name} placeholder="Например, Вечер" onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && create()} />
      </SettingRow>
      <SettingRow title="Значок и цвет">
        <div className="col" style={{ gap: 6 }}>
          <div className="row" style={{ gap: 4, flexWrap: "wrap", maxWidth: 360 }}>
            {ICONS.map((i) => (
              <button key={i} className={"btn small icon" + (icon === i ? " primary" : "")} onClick={() => setIcon(i)}><L name={i} size={15} /></button>
            ))}
          </div>
          <div className="row" style={{ gap: 4 }}>
            {COLORS.map((c) => (
              <button key={c} onClick={() => setColor(c)} style={{ width: 22, height: 22, borderRadius: 7, border: color === c ? "2px solid var(--text)" : "1px solid var(--line)", background: c, cursor: "pointer" }} />
            ))}
          </div>
        </div>
      </SettingRow>
      <SettingRow title="Что запоминать" desc="Хоткеи, автозапуск и серверы в профили не попадают.">
        <div className="chips" style={{ maxWidth: 420 }}>
          {Object.entries(SECTION_NAMES).map(([k, v]) => (
            <button key={k} className={"chip" + (secs.includes(k) ? " on" : "")} onClick={() => setSecs(secs.includes(k) ? secs.filter((x) => x !== k) : [...secs, k])}>{v}</button>
          ))}
        </div>
      </SettingRow>
      <div className="row" style={{ gap: 8, marginTop: 10 }}>
        <button className="btn primary" disabled={!name.trim() || secs.length === 0} onClick={create}><L name="Plus" size={15} /> Сохранить профиль</button>
        <button className="btn" onClick={importFile}><L name="Download" size={15} /> Добавить из файла</button>
      </div>
    </div>
  );
}

function ProfileMeta({ p, onDone }: { p: Profile; onDone: () => void }) {
  const [name, setName] = useState(p.name);
  const [hk, setHk] = useState(p.hotkey);
  const [icon, setIcon] = useState(p.icon);
  const [color, setColor] = useState(p.color);
  const [apps, setApps] = useState((p.auto_apps ?? []).join(", "));
  const [at, setAt] = useState(p.auto_time ?? "");
  return (
    <div className="col" style={{ gap: 6, borderTop: "1px solid var(--line)", paddingTop: 8 }}>
      <input className="input" value={name} onChange={(e) => setName(e.target.value)} />
      <HotkeyInput value={hk} onChange={setHk} placeholder="Хоткей профиля" />
      <div className="row" style={{ gap: 3, flexWrap: "wrap" }}>
        {ICONS.map((i) => <button key={i} className={"btn small icon" + (icon === i ? " primary" : "")} onClick={() => setIcon(i)}><L name={i} size={13} /></button>)}
      </div>
      <div className="row" style={{ gap: 3 }}>
        {COLORS.map((c) => <button key={c} onClick={() => setColor(c)} style={{ width: 18, height: 18, borderRadius: 6, border: color === c ? "2px solid var(--text)" : "1px solid var(--line)", background: c, cursor: "pointer" }} />)}
      </div>
      <div className="dim" style={{ fontSize: 11.5, marginTop: 4 }}>Включать сам, когда открыта программа (через запятую, например cs2.exe, obs64). Когда она закроется, вернётся прежний профиль.</div>
      <input className="input mono" placeholder="game.exe, obs64" value={apps} onChange={(e) => setApps(e.target.value)} />
      <div className="row" style={{ gap: 6, fontSize: 12 }}>
        <span className="dim">Каждый день в</span>
        <input className="input" type="time" style={{ width: 110 }} value={at} onChange={(e) => setAt(e.target.value)} />
      </div>
      <button className="btn small primary" onClick={() => profilesApi.meta(p.id, { name, hotkey: hk, icon, color, autoApps: apps.split(/[,;\s]+/).filter(Boolean), autoTime: at }).then(onDone).catch((e) => toast(String(e), "err"))}>Готово</button>
    </div>
  );
}

export function LauncherSettings() {
  const [l, patch] = useSection("launcher");
  const [g, patchG] = useSection("general");
  const engines = [
    { id: "https://www.google.com/search?q=", label: "Google" },
    { id: "https://yandex.ru/search/?text=", label: "Яндекс" },
    { id: "https://duckduckgo.com/?q=", label: "DuckDuckGo" },
    { id: "https://www.bing.com/search?q=", label: "Bing" },
  ];
  return (
    <div>
      <Head title="Поиск программ" sub="Окно поиска по хоткею: программы из меню «Пуск» и Microsoft Store, открытые окна, параметры Windows, действия ShellPlus и профили. Ещё он считает (2+2*2), открывает пути (C:\\, ~\\Downloads) и сайты, а строка с «>» выполняет команду в терминале." />
      <SettingRow title="Хоткей">
        <div style={{ width: 220 }}><HotkeyInput value={g.hotkeys?.launcher ?? ""} onChange={(v) => patchG({ hotkeys: { ...g.hotkeys, launcher: v } })} /></div>
      </SettingRow>
      <SettingRow title="Поиск в интернете" desc="Последняя строка выдачи ищет набранное здесь.">
        <Seg value={engines.some((e) => e.id === l.search_url) ? l.search_url : "custom"} onChange={(v) => v !== "custom" && patch({ search_url: v })} options={[...engines, { id: "custom", label: "Свой" }]} />
      </SettingRow>
      <SettingRow title="Адрес поиска" desc="Запрос дописывается в конец адреса.">
        <input className="input mono" style={{ width: 360 }} value={l.search_url} onChange={(e) => patch({ search_url: e.target.value })} />
      </SettingRow>
      <SettingRow title="Сколько результатов показывать">
        <Seg value={l.max_results} onChange={(v) => patch({ max_results: v })} options={[{ id: 20, label: "20" }, { id: 40, label: "40" }, { id: 80, label: "80" }]} />
      </SettingRow>
      <SettingRow title="Обновить список программ" desc="Сам обновляется раз в 10 минут, когда открываешь поиск.">
        <button className="btn" onClick={() => invoke("launcher_reindex").then(() => toast("Список обновляется"))}><L name="RotateCw" size={15} /> Обновить</button>
      </SettingRow>
      <SettingRow title="Открыть поиск сейчас">
        <button className="btn primary" onClick={() => invoke("run_action", { action: { type: "builtin", name: "launcher" } })}><L name="Search" size={15} /> Открыть</button>
      </SettingRow>
      <SettingRow title="Показывать открытые окна">
        <Toggle on={l.show_windows !== false} onChange={(v) => patch({ show_windows: v })} />
      </SettingRow>
    </div>
  );
}
