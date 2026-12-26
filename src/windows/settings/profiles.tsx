import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { motion } from "framer-motion";
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { HotkeyInput, SettingRow, Seg, Toggle, toast, useConfirm } from "../../components/ui";
import { api, inTauri, invoke } from "../../lib/ipc";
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

interface OsStatus {
  windows: boolean;
  identity: boolean;
  access: string;
  dev_mode: boolean;
  registered: boolean;
  polling: boolean;
}

export function WindowsFilesSettings() {
  const [g, patch] = useSection("general");
  const [os, setOs] = useState<OsStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [kept, setKept] = useState<string[]>([]);
  const [exclude, setExclude] = useState(((g.keeper_exclude as string[]) ?? []).join(", "));
  const load = () => {
    if (!inTauri) return setOs({ windows: true, identity: false, access: "no_identity", dev_mode: false, registered: false, polling: false });
    invoke<OsStatus>("os_notif_status").then(setOs).catch(() => {});
    invoke<string[]>("keeper_list").then(setKept).catch(() => {});
  };
  useEffect(load, []);
  const run = (cmd: string) => {
    setBusy(true);
    invoke<string>(cmd).then((m) => m && toast(m)).catch((e) => toast(String(e), "err")).finally(() => (setBusy(false), load()));
  };
  const accessText: Record<string, string> = {
    allowed: "Доступ есть, уведомления других программ приходят на остров",
    denied: "Windows запретила доступ. Разреши его в Параметры → Конфиденциальность → Уведомления",
    unspecified: "Пакет работает, осталось разрешить доступ",
    no_identity: os?.registered ? "Пакет создан, но ShellPlus запущен без него. Перезапусти программу" : "Нужен пакет рядом с exe, без него Windows не отдаёт уведомления",
  };
  return (
    <div>
      <Head title="Окна и файлы" sub="Колесо действий при перетаскивании файла, перетаскивание сквозь окна, громкость колесом мыши, запоминание мест окон, монитор мелькнувших окон и уведомления других программ." />
      <div className="group-title">Уведомления других программ</div>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px", lineHeight: 1.5 }}>
        Windows отдаёт уведомления только программам с «удостоверением пакета». ShellPlus регистрирует маленький пакет рядом со своим exe (sparse package) и просит доступ к уведомлениям. Для неподписанного пакета в Windows должен быть включён режим разработчика (Параметры → Система → Для разработчиков). После регистрации ShellPlus нужно перезапустить.
      </div>
      <SettingRow title="Состояние" desc={os ? accessText[os.access] ?? os.access : "…"}>
        <span className={"badge"}>{os?.access === "allowed" ? "работает" : os?.identity ? "ждёт доступа" : "выключено"}</span>
      </SettingRow>
      {os && !os.dev_mode && !os.identity && (
        <SettingRow title="Режим разработчика выключен" desc="Без него Windows не зарегистрирует неподписанный пакет.">
          <button className="btn" onClick={() => invoke("run_action", { action: { type: "open", path: "ms-settings:developers" } })}>Открыть параметры</button>
        </SettingRow>
      )}
      <div className="row" style={{ gap: 8, margin: "6px 0 10px" }}>
        {!os?.identity && <button className="btn primary" disabled={busy} onClick={() => run("os_notif_setup")}><L name="BellRing" size={15} /> Зарегистрировать пакет</button>}
        {os?.identity && os.access !== "allowed" && <button className="btn primary" disabled={busy} onClick={() => run("os_notif_request")}><L name="Check" size={15} /> Разрешить доступ</button>}
        {os?.registered && <button className="btn" disabled={busy} onClick={() => run("os_notif_remove")}>Удалить пакет</button>}
      </div>
      <SettingRow title="Показывать их на острове">
        <Toggle on={g.os_notifications !== false} onChange={(v) => patch({ os_notifications: v })} />
      </SettingRow>

      <div className="group-title">Колесо действий для файлов</div>
      <SettingRow title="Колесо при перетаскивании" desc="Начни тащить файл из Проводника или с рабочего стола и нажми клавишу: появится колесо. Отпусти файл на действии: JPG, PNG, WebP, сжать, убрать однотонный фон, ZIP, квадрат, в буфер, путь, кто держит файл. Всё делается на компьютере, новые файлы кладутся рядом.">
        <Toggle on={g.file_wheel !== false} onChange={(v) => patch({ file_wheel: v })} />
      </SettingRow>
      <SettingRow title="Клавиша">
        <Seg value={(g.file_wheel_key as string) ?? "alt"} onChange={(v) => patch({ file_wheel_key: v })} options={[{ id: "alt", label: "Alt" }, { id: "ctrl", label: "Ctrl" }, { id: "shift", label: "Shift" }]} />
      </SettingRow>
      <SettingRow title="Перетаскивание сквозь окна" desc="Тащишь файл из Проводника и жмёшь Shift — окно Проводника становится прозрачным для мыши, и файл можно бросить в окно позади него. После отпускания всё возвращается. Не работает, если для колеса выбран Shift.">
        <Toggle on={!!g.drag_through} onChange={(v) => patch({ drag_through: v })} />
      </SettingRow>

      <div className="group-title">Громкость колесом мыши</div>
      <SettingRow title="Над значком программы" desc="Крути колесо над значком в доке или на панели задач Windows — меняется громкость этой программы, остров показывает уровень.">
        <Toggle on={g.wheel_volume !== false} onChange={(v) => patch({ wheel_volume: v })} />
      </SettingRow>

      <div className="group-title">Места окон</div>
      <SettingRow title="Запоминать, где были окна" desc="Когда программа снова открывает окно, ShellPlus ставит его туда, где оно было в прошлый раз, с тем же размером. Для каждого набора мониторов место своё, а окно за пределами экранов переедет в центр.">
        <Toggle on={!!g.window_keeper} onChange={(v) => patch({ window_keeper: v })} />
      </SettingRow>
      <SettingRow title="Не трогать программы" desc="Имена exe через запятую.">
        <input className="input mono" style={{ width: 300 }} value={exclude} placeholder="obs64.exe, game.exe" onChange={(e) => setExclude(e.target.value)} onBlur={() => patch({ keeper_exclude: exclude.split(/[,;\s]+/).filter(Boolean) })} />
      </SettingRow>
      <SettingRow title={`Запомнено программ: ${kept.length}`} desc={kept.slice(0, 12).join(", ")}>
        <button className="btn" disabled={kept.length === 0} onClick={() => invoke("keeper_forget", { exe: null }).then(load)}>Забыть все</button>
      </SettingRow>

      <div className="group-title">Монитор мелькнувших окон</div>
      <SettingRow title="Следить всегда" desc="Без этой галочки список пишется, только пока открыт монитор. Слежение раз в 0,2 с немного грузит процессор.">
        <Toggle on={!!g.ghost_always} onChange={(v) => patch({ ghost_always: v })} />
      </SettingRow>
      <SettingRow title="Открыть монитор" desc="Что мелькнуло и пропало, какая программа держит файл.">
        <button className="btn" onClick={() => api.openWindow("ghost")}><L name="ScanEye" size={15} /> Открыть</button>
      </SettingRow>
    </div>
  );
}
