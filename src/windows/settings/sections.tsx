import { emit } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { motion } from "framer-motion";
import { useEffect, useState } from "react";
import { Icon, L } from "../../components/Icon";
import { RadialWheel } from "../../components/RadialWheel";
import { HotkeyInput, Seg, SettingRow, Slider, Toggle, toast } from "../../components/ui";
import { api, inTauri, invoke } from "../../lib/ipc";
import { useApp } from "../../lib/store";
import { PRESET_LIST } from "../../lib/theme";
import type { Config, GridBlock, Place, PinnedApp, WeProp } from "../../lib/types";
import { renderTemplate, TEMPLATE_TOKENS, WORLD_ZONES } from "../../lib/template";
import { useDebounced } from "../../lib/util";
import { weatherInfo } from "../../lib/weather";
import { BLOCKS } from "../island/blocks";
import { ColorRow, IconPicker } from "../editor/Inspector";
import { VIS_STYLES, Visualizer } from "../../components/Visualizer";

export function useSection<K extends keyof Config>(name: K) {
  const value = useApp((s) => s.config![name]);
  const patch = (p: Partial<Config[K]>) => useApp.getState().patchSection(name, p).catch((e) => toast(String(e), "err"));
  return [value, patch] as const;
}

export function Head({ title, sub }: { title: string; sub?: string }) {
  return (
    <>
      <div className="section-title">{title}</div>
      {sub && <div className="section-sub">{sub}</div>}
    </>
  );
}

export function Welcome() {
  return (
    <div>
      <Head title="Привет! Это ShellPlus" sub="Лёгкая надстройка над Windows. Она живёт в трее и ничего не меняет в системе: закрыл программу — Windows снова обычная." />
      <div className="welcome-grid">
        {[
          ["Sparkles", "Остров сверху", "Наведи мышь на каплю вверху экрана — она раскроется в панель с музыкой, погодой и кнопками."],
          ["Command", "Круговое меню", "Зажми Alt+Q — появится колесо. Оно пустое: собери его в редакторе из своих действий."],
          ["Music", "Музыка и текст", "Включи трек в Яндекс Музыке, Spotify или браузере — остров покажет его и синхронный текст песни."],
          ["Palette", "Дизайн", "Выбери тему и цвет в разделе «Вид и темы». Всё меняется сразу."],
        ].map(([icon, t, d]) => (
          <div key={t} className="tile welcome-card">
            <L name={icon} size={24} />
            <div style={{ fontWeight: 600, marginTop: 8 }}>{t}</div>
            <div className="dim" style={{ fontSize: 13, marginTop: 4, lineHeight: 1.45 }}>{d}</div>
          </div>
        ))}
      </div>
      <div className="row" style={{ marginTop: 18 }}>
        <button className="btn primary" onClick={() => api.openWindow("editor")}>
          <L name="Network" size={16} /> Собрать колесо
        </button>
        <button className="btn" onClick={() => api.openWindow("settings", "weather")}>
          <L name="CloudSun" size={16} /> Указать город для погоды
        </button>
      </div>
    </div>
  );
}

function ThemeCard({ id, name, desc, active, mode }: { id: string; name: string; desc: string; active: boolean; mode: "light" | "dark" }) {
  const [, patch] = useSection("general");
  const demo = [
    { id: "1", label: "", icon: "lucide:Globe", action: { type: "none" as const } },
    { id: "2", label: "", icon: "lucide:Music", action: { type: "none" as const } },
    { id: "3", label: "", icon: "lucide:Camera", action: { type: "none" as const } },
    { id: "4", label: "", icon: "lucide:Lock", action: { type: "none" as const } },
    { id: "5", label: "", icon: "lucide:SquareTerminal", action: { type: "none" as const } },
  ];
  return (
    <motion.button
      className={"theme-card" + (active ? " on" : "")}
      data-preset={id}
      data-mode={mode}
      whileHover={{ y: -4 }}
      onMouseEnter={() => inTauri && emit("theme://preview", { preset: id })}
      onMouseLeave={() => inTauri && emit("theme://preview", null)}
      onClick={() => {
        if (inTauri) emit("theme://preview", null);
        patch({ preset: id as Config["general"]["preset"] });
      }}
    >
      <div className={"theme-sample preset-" + id + " mode-" + mode}>
        <div className="mini-island">
          <span>22:41</span>
          <span className="mini-eq"><i /><i /><i /></span>
        </div>
        <div className="mini-wheel">
          <RadialWheel items={demo} cx={150} cy={150} name="" hover={{ ring: 1, index: 1 }} openSub={null} preview />
        </div>
      </div>
      <div className="theme-meta">
        <div style={{ fontWeight: 600 }}>{name}</div>
        <div className="dim" style={{ fontSize: 12 }}>{desc}</div>
      </div>
    </motion.button>
  );
}

export function Appearance() {
  const [g, patch] = useSection("general");
  const mode = document.documentElement.dataset.mode === "light" ? "light" : "dark";
  return (
    <div>
      <Head title="Вид и темы" sub="Наведи на карточку — тема сразу примерится к острову и колесу. Нажми — применится." />
      <div className="theme-grid">
        {PRESET_LIST.map((p) => (
          <ThemeCard key={p.id} id={p.id} name={p.name} desc={p.desc} active={g.preset === p.id} mode={mode} />
        ))}
      </div>
      <div className="group-title">Светлая или тёмная</div>
      <SettingRow title="Режим" desc="«По времени» — светлая днём и тёмная вечером, «Как в Windows» — следует системной настройке.">
        <Seg
          value={g.theme}
          onChange={(v) => patch({ theme: v })}
          options={[
            { id: "light", label: "Светлая" },
            { id: "dark", label: "Тёмная" },
            { id: "system", label: "Как в Windows" },
            { id: "time", label: "По времени" },
          ]}
        />
      </SettingRow>
      {g.theme === "time" && (
        <SettingRow title="Светлая с … до …">
          <input className="input" style={{ width: 90 }} type="time" value={g.light_from} onChange={(e) => patch({ light_from: e.target.value })} />
          <input className="input" style={{ width: 90 }} type="time" value={g.dark_from} onChange={(e) => patch({ dark_from: e.target.value })} />
        </SettingRow>
      )}
      <div className="group-title">Акцент и материал</div>
      <SettingRow title="Цвет акцента">
        <ColorRow value={g.accent} onChange={(c) => patch({ accent: c || "#7c5cff" })} />
      </SettingRow>
      <SettingRow title="Акцент из обложки" desc="Пока играет музыка, цвет острова подстраивается под обложку трека.">
        <Toggle on={g.accent_from_cover} onChange={(v) => patch({ accent_from_cover: v })} />
      </SettingRow>
      <SettingRow title="Размытие" desc="Сила размытия под панелями.">
        <div style={{ width: 220 }}>
          <Slider value={g.blur} min={0} max={40} onChange={(v) => patch({ blur: v })} suffix=" px" />
        </div>
      </SettingRow>
      <SettingRow title="Непрозрачность панелей">
        <div style={{ width: 220 }}>
          <Slider value={g.opacity} min={0.3} max={1} step={0.01} onChange={(v) => patch({ opacity: v })} />
        </div>
      </SettingRow>
      <SettingRow title="Меньше движения" desc="Сокращает анимации до простого появления. «Как в Windows» следует системной настройке.">
        <Seg
          value={g.reduce_motion}
          onChange={(v) => patch({ reduce_motion: v })}
          options={[
            { id: "system", label: "Как в Windows" },
            { id: "on", label: "Да" },
            { id: "off", label: "Нет" },
          ]}
        />
      </SettingRow>
      <SettingRow title="Шрифт">
        <select className="input" style={{ width: 220 }} value={g.font} onChange={(e) => patch({ font: e.target.value })}>
          <option value="Segoe UI Variable">Segoe UI Variable</option>
          <option value="Inter">Inter</option>
          <option value="Segoe UI">Segoe UI</option>
          <option value="Bahnschrift">Bahnschrift</option>
        </select>
      </SettingRow>
    </div>
  );
}

const HOTKEY_NAMES: Record<string, string> = {
  clipboard: "История буфера обмена",
  screenshot: "Скриншот области",
  theme_toggle: "Сменить тему",
  island_toggle: "Показать или спрятать остров",
  launcher: "Поиск программ",
  color_picker: "Пипетка",
  dnd_toggle: "Не беспокоить",
  profile_next: "Следующий профиль",
};

export function General() {
  const [g, patch] = useSection("general");
  const [info, setInfo] = useState<{ version: string; config_dir: string } | null>(null);
  useEffect(() => {
    api.appInfo().then(setInfo);
  }, []);
  return (
    <div>
      <Head title="Общие" />
      <SettingRow title="Запускать вместе с Windows">
        <Toggle on={g.autostart} onChange={(v) => patch({ autostart: v })} />
      </SettingRow>
      <div className="group-title">Хоткеи</div>
      {Object.keys(HOTKEY_NAMES).map((k) => (
        <SettingRow key={k} title={HOTKEY_NAMES[k]}>
          <div style={{ width: 220 }}>
            <HotkeyInput value={g.hotkeys?.[k] ?? ""} onChange={(v) => patch({ hotkeys: { ...g.hotkeys, [k]: v } })} />
          </div>
        </SettingRow>
      ))}
      <div className="dim" style={{ fontSize: 12.5, margin: "8px 4px" }}>Хоткеи колёс задаются в редакторе колёс, хоткеи профилей — в разделе «Профили».</div>
      <div className="group-title">Горячие углы</div>
      <HotCorners />
      <SettingRow title="Отступ при раскладке окон" desc="Действия «Окно: левая половина» и другие из колеса, поиска и горячих углов оставляют такой зазор между окнами.">
        <div style={{ width: 220 }}><Slider value={(g.snap_gap as number) ?? 8} min={0} max={24} onChange={(v) => patch({ snap_gap: v })} suffix=" px" /></div>
      </SettingRow>
      <div className="group-title">Не беспокоить</div>
      <SettingRow title="Не беспокоить" desc="Карточки острова не всплывают, а копятся в центре уведомлений. Ошибки показываются всё равно.">
        <Toggle on={!!g.dnd} onChange={(v) => invoke("cc_dnd", { on: v }).catch((e) => toast(String(e), "err"))} />
      </SettingRow>
      <SettingRow title="Заодно глушить уведомления Windows" desc="Вместе с режимом выключает всплывающие уведомления Windows и включает их обратно, когда режим снят.">
        <Toggle on={g.dnd_windows !== false} onChange={(v) => patch({ dnd_windows: v })} />
      </SettingRow>
      <SettingRow title="Помодоро включает «Не беспокоить»" desc="Пока идёт помодоро-таймер на 25 минут, уведомления копятся, а когда он закончится — режим снимется сам.">
        <Toggle on={g.focus_dnd !== false} onChange={(v) => patch({ focus_dnd: v })} />
      </SettingRow>
      <div className="group-title">Файлы</div>
      <SettingRow title="Папка настроек" desc={info ? info.config_dir : ""}>
        <button className="btn" onClick={() => api.openConfigDir()}>
          <L name="FolderOpen" size={15} /> Открыть
        </button>
      </SettingRow>
      <SettingRow title="Выйти из ShellPlus" desc="Windows вернётся к обычному виду.">
        <button className="btn danger" onClick={() => api.quit()}>
          <L name="LogOut" size={15} /> Выход
        </button>
      </SettingRow>
    </div>
  );
}

function HotCorners() {
  const [g, patch] = useSection("general");
  const [list, setList] = useState<{ id: string; label: string }[]>([]);
  useEffect(() => {
    api.builtins().then((b) => setList(b ?? []));
  }, []);
  const hc = (g.hot_corners as Record<string, string>) ?? { tl: "", tr: "", bl: "", br: "" };
  const names: [string, string][] = [["tl", "Левый верхний"], ["tr", "Правый верхний"], ["bl", "Левый нижний"], ["br", "Правый нижний"]];
  return (
    <>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px" }}>Подведи мышь в угол экрана и задержи на четверть секунды. В играх углы не срабатывают.</div>
      {names.map(([k, label]) => (
        <SettingRow key={k} title={label}>
          <select className="input" style={{ width: 260 }} value={hc[k] ?? ""} onChange={(e) => patch({ hot_corners: { ...hc, [k]: e.target.value } })}>
            <option value="">Ничего</option>
            {list.map((b) => <option key={b.id} value={b.id}>{b.label}</option>)}
          </select>
        </SettingRow>
      ))}
    </>
  );
}

export function PinnedApps({ apps, onChange }: { apps: PinnedApp[]; onChange: (a: PinnedApp[]) => void }) {
  const add = async () => {
    if (!inTauri) return;
    const p = await openDialog({ multiple: false, filters: [{ name: "Программы и ярлыки", extensions: ["exe", "lnk", "url", "bat"] }] });
    if (typeof p === "string") {
      const name = p.split(/[\\/]/).pop()!.replace(/\.(exe|lnk|url|bat)$/i, "");
      onChange([...apps, { label: name, path: p }]);
    }
  };
  return (
    <div className="col" style={{ gap: 6 }}>
      {apps.map((a, i) => (
        <div key={i} className="row pinned-row">
          <IconPicker value={a.icon ?? ""} onChange={(icon) => onChange(apps.map((x, j) => (j === i ? { ...x, icon } : x)))} />
          <input className="input" value={a.label} onChange={(e) => onChange(apps.map((x, j) => (j === i ? { ...x, label: e.target.value } : x)))} />
          <span className="dim ellipsis" style={{ fontSize: 12, maxWidth: 240 }} title={a.path}>{a.path}</span>
          <button className="btn small icon ghost danger" onClick={() => onChange(apps.filter((_, j) => j !== i))}>
            <L name="X" size={14} />
          </button>
        </div>
      ))}
      <button className="btn" style={{ alignSelf: "flex-start" }} onClick={add}>
        <L name="Plus" size={15} /> Закрепить программу
      </button>
    </div>
  );
}

export function IslandSettings() {
  const [isl, patch] = useSection("island");
  const showNames: Record<string, string> = { time: "Время", weather: "Погода", music: "Музыка", timer: "Таймер", mascot: "Маскот", server: "Статус сервера" };
  const tabNames: Record<string, string> = { home: "Главная", control: "Пункт управления", music: "Музыка", weather: "Погода", notifications: "Уведомления", clipboard: "Буфер", servers: "Серверы", telegram: "Telegram" };
  const allTabs = Object.keys(tabNames);
  return (
    <div>
      <Head title="Остров" sub="Капля сверху экрана. При наведении растекается в панель, события показывает короткой карточкой." />
      <SettingRow title="Показывать остров">
        <Toggle on={isl.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <div className="group-title">Свёрнутый вид</div>
      <div className="chips">
        {Object.keys(showNames).map((k) => (
          <button key={k} className={"chip" + (isl.show[k as keyof typeof isl.show] ? " on" : "")} onClick={() => patch({ show: { ...isl.show, [k]: !isl.show[k as keyof typeof isl.show] } })}>
            {showNames[k]}
          </button>
        ))}
      </div>
      <div className="group-title">Вкладки панели</div>
      <div className="chips">
        {allTabs.map((t) => (
          <button
            key={t}
            className={"chip" + (isl.tabs.includes(t) ? " on" : "")}
            onClick={() => patch({ tabs: isl.tabs.includes(t) ? isl.tabs.filter((x) => x !== t) : allTabs.filter((x) => x === t || isl.tabs.includes(x)) })}
          >
            {tabNames[t]}
          </button>
        ))}
      </div>
      <div className="group-title">Оформление</div>
      <SettingRow title="Стиль острова">
        <Seg value={isl.style ?? "default"} onChange={(v) => patch({ style: v })} options={[{ id: "default", label: "Стекло" }, { id: "liquid", label: "Жидкое стекло" }, { id: "outline", label: "Контур" }]} />
      </SettingRow>
      <SettingRow title="Сезонное украшение" desc="«По дате»: гирлянда с 15 декабря по 14 января, потом снег, весной лепестки, летом искры, осенью листья.">
        <Seg
          value={isl.season ?? "auto"}
          onChange={(v) => patch({ season: v })}
          options={[{ id: "auto", label: "По дате" }, { id: "newyear", label: "Гирлянда" }, { id: "winter", label: "Снег" }, { id: "spring", label: "Весна" }, { id: "summer", label: "Лето" }, { id: "autumn", label: "Осень" }, { id: "off", label: "Нет" }]}
        />
      </SettingRow>
      <SettingRow title="Живой эквалайзер" desc="Пока играет музыка, свёрнутый остров показывает настоящий спектр звука, а не анимацию.">
        <Toggle on={isl.visualizer !== false} onChange={(v) => patch({ visualizer: v })} />
      </SettingRow>
      <div className="group-title">Блоки «Главной»</div>
      <HomeEditor />
      <div className="group-title">Закреплённые программы</div>
      <PinnedApps apps={isl.pinned_apps} onChange={(a) => patch({ pinned_apps: a })} />
      <div className="group-title">Место и размер</div>
      <SettingRow title="Где стоит">
        <Seg
          value={isl.position}
          onChange={(v) => patch({ position: v })}
          options={[
            { id: "left", label: "Слева" },
            { id: "center", label: "По центру" },
            { id: "right", label: "Справа" },
            { id: "bottom", label: "Снизу" },
            ...(isl.position === "custom" ? [{ id: "custom" as const, label: "Своё место" }] : []),
          ]}
        />
      </SettingRow>
      <SettingRow title="Монитор" desc="0 — основной.">
        <input className="input" type="number" min={0} max={8} style={{ width: 80 }} value={isl.monitor} onChange={(e) => patch({ monitor: Math.max(0, Number(e.target.value) || 0) })} />
      </SettingRow>
      <SettingRow title="Отступ от верхнего края">
        <div style={{ width: 220 }}><Slider value={isl.offset_y} min={0} max={60} onChange={(v) => patch({ offset_y: v })} suffix=" px" /></div>
      </SettingRow>
      <SettingRow title="Ширина свёрнутого">
        <div style={{ width: 220 }}><Slider value={isl.collapsed_width} min={140} max={360} onChange={(v) => patch({ collapsed_width: v })} suffix=" px" /></div>
      </SettingRow>
      <SettingRow title="Размер панели">
        <div style={{ width: 220 }} className="col">
          <Slider value={isl.expanded_width} min={560} max={1000} step={10} onChange={(v) => patch({ expanded_width: v })} suffix=" px" />
          <Slider value={isl.expanded_height} min={320} max={640} step={10} onChange={(v) => patch({ expanded_height: v })} suffix=" px" />
        </div>
      </SettingRow>
      <SettingRow title="Скругление панели">
        <div style={{ width: 220 }}><Slider value={isl.radius} min={8} max={40} onChange={(v) => patch({ radius: v })} suffix=" px" /></div>
      </SettingRow>
      <SettingRow title="Когда прятаться" desc="«Никогда» — остров держится поверх игр в оконном и безрамочном режиме. В эксклюзивном полноэкранном режиме игра рисует мимо Windows, и поверх неё не видно ни одного окна. «Всегда» — тонкая полоска, выезжает, когда подводишь мышь к краю.">
        <Seg
          value={isl.hide_mode}
          onChange={(v) => patch({ hide_mode: v })}
          options={[{ id: "fullscreen", label: "На весь экран" }, { id: "games", label: "В играх" }, { id: "always", label: "Всегда" }, { id: "never", label: "Никогда, и в играх" }]}
        />
      </SettingRow>
      <SettingRow title="Уступать место" desc="Остров можно перетащить мышью в любое место (на раскрытом — с зажатым Alt). А чтобы кликнуть по вкладке браузера под ним: с зажатым Ctrl остров уезжает и пропускает клики. В режиме «Над развёрнутым окном» он уступает сам, а открыть его тогда можно с зажатым Alt.">
        <Seg value={isl.yield ?? "maximized"} onChange={(v) => patch({ yield: v })} options={[{ id: "off", label: "Нет" }, { id: "ctrl", label: "С Ctrl" }, { id: "maximized", label: "Над развёрнутым окном" }]} />
      </SettingRow>
      <SettingRow title="Прятать остров в играх" desc="Включи, если в игре проседают кадры. Когда выключено, остров поверх игры работает в экономном режиме: без анимаций и размытия.">
        <Toggle on={isl.hide_mode === "games" || isl.hide_mode === "fullscreen"} onChange={(v) => patch({ hide_mode: v ? "fullscreen" : "never" })} />
      </SettingRow>
      <SettingRow title="Задержка сворачивания">
        <div style={{ width: 220 }}><Slider value={isl.collapse_delay_ms} min={100} max={1500} step={50} onChange={(v) => patch({ collapse_delay_ms: v })} suffix=" мс" /></div>
      </SettingRow>
    </div>
  );
}

function HomeEditor() {
  const [isl, patch] = useSection("island");
  const blocks = isl.home;
  const [drag, setDrag] = useState<string | null>(null);
  const COLS = 6, ROWS = 3;
  const occupied = (id: string, x: number, y: number, w: number, h: number) =>
    blocks.some((b) => b.id !== id && x < b.x + b.w && x + w > b.x && y < b.y + b.h && y + h > b.y);
  const place = (id: string, x: number, y: number) => {
    const b = blocks.find((q) => q.id === id);
    if (!b) return;
    const nx = Math.min(Math.max(0, x), COLS - b.w), ny = Math.min(Math.max(0, y), ROWS - b.h);
    if (occupied(id, nx, ny, b.w, b.h)) return toast("Это место занято другим блоком", "err");
    patch({ home: blocks.map((q) => (q.id === id ? { ...q, x: nx, y: ny } : q)) });
  };
  const resize = (id: string, dw: number, dh: number) => {
    const b = blocks.find((q) => q.id === id)!;
    const def = BLOCKS[b.kind];
    const w = Math.min(COLS - b.x, Math.max(def?.min[0] ?? 1, b.w + dw));
    const h = Math.min(ROWS - b.y, Math.max(def?.min[1] ?? 1, b.h + dh));
    if (occupied(id, b.x, b.y, w, h)) return toast("Не хватает места", "err");
    patch({ home: blocks.map((q) => (q.id === id ? { ...q, w, h } : q)) });
  };
  const addBlock = (kind: string) => {
    const def = BLOCKS[kind];
    const [w, h] = def.min;
    for (let y = 0; y <= ROWS - h; y++)
      for (let x = 0; x <= COLS - w; x++)
        if (!occupied("", x, y, w, h)) return patch({ home: [...blocks, { id: kind + Date.now().toString(36), kind, x, y, w, h }] });
    toast("На «Главной» нет свободного места — убери или уменьши блок", "err");
  };
  return (
    <div className="home-editor">
      <div
        className="home-edit-grid"
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          if (!drag) return;
          const r = e.currentTarget.getBoundingClientRect();
          place(drag, Math.floor(((e.clientX - r.left) / r.width) * COLS), Math.floor(((e.clientY - r.top) / r.height) * ROWS));
          setDrag(null);
        }}
      >
        {Array.from({ length: COLS * ROWS }).map((_, i) => (
          <div key={i} className="cell" style={{ gridColumn: (i % COLS) + 1, gridRow: Math.floor(i / COLS) + 1 }} />
        ))}
        {blocks.map((b) => (
          <motion.div
            layout
            key={b.id}
            className="he-block"
            draggable
            onDragStart={() => setDrag(b.id)}
            style={{ gridColumn: `${b.x + 1} / span ${b.w}`, gridRow: `${b.y + 1} / span ${b.h}` }}
          >
            <L name={BLOCKS[b.kind]?.icon ?? "Square"} size={16} />
            <span className="ellipsis">{BLOCKS[b.kind]?.name ?? b.kind}</span>
            <div className="he-tools">
              <button title="Уже" onClick={() => resize(b.id, -1, 0)}>−</button>
              <button title="Шире" onClick={() => resize(b.id, 1, 0)}>+</button>
              <button title="Ниже" onClick={() => resize(b.id, 0, -1)}>↑</button>
              <button title="Выше" onClick={() => resize(b.id, 0, 1)}>↓</button>
              <button title="Убрать" onClick={() => patch({ home: blocks.filter((q) => q.id !== b.id) })}>×</button>
            </div>
          </motion.div>
        ))}
      </div>
      <div className="row" style={{ flexWrap: "wrap", gap: 6, marginTop: 8 }}>
        <span className="dim" style={{ fontSize: 12.5 }}>Добавить:</span>
        {Object.entries(BLOCKS).map(([k, d]) => (
          <button key={k} className="chip" onClick={() => addBlock(k)}>
            <L name={d.icon} size={14} /> {d.name}
          </button>
        ))}
      </div>
    </div>
  );
}

export function WheelsSection() {
  const wheels = useApp((s) => s.wheels);
  return (
    <div>
      <Head title="Круговые меню" sub="Зажми хоткей — у курсора появится колесо. Веди мышь к сектору и отпускай клавишу, или кликай. Esc закрывает." />
      <div className="wheel-cards">
        {wheels.map((w) => (
          <button key={w.id} className="tile wheel-card" onClick={() => api.openWindow("editor", w.id)}>
            <div className="wheel-card-preview">
              <div style={{ position: "absolute", width: 600, height: 600, left: "50%", top: "50%", transform: "translate(-50%,-50%) scale(.3)" }}>
                <RadialWheel items={w.items} cx={300} cy={300} name={w.name} hover={{ ring: 0, index: -1 }} openSub={null} preview />
              </div>
            </div>
            <div className="row" style={{ padding: "10px 12px" }}>
              <div className="grow" style={{ textAlign: "left" }}>
                <div style={{ fontWeight: 600 }}>{w.name}</div>
                <div className="dim" style={{ fontSize: 12 }}>{w.items.length} секторов{w.apps.length ? ` · ${w.apps.join(", ")}` : ""}</div>
              </div>
              {w.hotkey && <span className="kbd">{w.hotkey}</span>}
            </div>
          </button>
        ))}
      </div>
      <button className="btn primary" style={{ marginTop: 14 }} onClick={() => api.openWindow("editor")}>
        <L name="Network" size={16} /> Открыть редактор
      </button>
    </div>
  );
}

export function MusicSettings() {
  const [m, patch] = useSection("music");
  const media = useApp((s) => s.media);
  return (
    <div>
      <Head title="Музыка и текст песни" sub="Трек берётся из системного медиасеанса Windows: подойдёт Яндекс Музыка, Spotify, браузер, AIMP и всё, что видно в регуляторе громкости." />
      <div className="tile now-playing">
        {media?.available ? (
          <>
            <div className="np-cover">{media.cover ? <img src={media.cover} alt="" /> : <L name="Music2" size={22} />}</div>
            <div className="grow">
              <div style={{ fontWeight: 600 }}>{media.title}</div>
              <div className="dim">{media.artist}</div>
              <div className="dim" style={{ fontSize: 11.5 }}>Источник: {media.app || "неизвестно"}</div>
            </div>
            <span className="badge">{media.playing ? "играет" : "пауза"}</span>
          </>
        ) : (
          <span className="dim">Сейчас ничего не играет</span>
        )}
      </div>
      <SettingRow title="Музыка в острове">
        <Toggle on={m.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Карточка при смене трека">
        <Toggle on={m.track_cards} onChange={(v) => patch({ track_cards: v })} />
      </SettingRow>
      <div className="group-title">Визуализатор</div>
      <SettingRow title="Визуализатор музыки" desc="Спектр системного звука: в острове, в блоке «Визуализатор» и на живых обоях.">
        <Toggle on={m.visualizer !== false} onChange={(v) => patch({ visualizer: v })} />
      </SettingRow>
      <div className="vis-gallery">
        {VIS_STYLES.map((v) => (
          <button key={v.id} className={"vis-card tile" + ((m.visualizer_style ?? "bars") === v.id ? " on" : "")} onClick={() => patch({ visualizer_style: v.id })}>
            <div className="vis-prev"><Visualizer who="island" style={v.id} bars={24} fps={20} active={true} /></div>
            <span>{v.name}</span>
          </button>
        ))}
      </div>
      <div className="group-title">Текст песни (LRCLIB)</div>
      <SettingRow title="Искать текст песни" desc="Синхронный текст по названию и длительности, кэш на диске. Нет синхронного — показываем обычный.">
        <Toggle on={m.lyrics} onChange={(v) => patch({ lyrics: v })} />
      </SettingRow>
      <SettingRow title="Крупный текст поверх обоев" desc="Под окнами, над рабочим столом. Клики проходят насквозь.">
        <Toggle on={m.lyrics_overlay} onChange={(v) => patch({ lyrics_overlay: v })} />
      </SettingRow>
      <SettingRow title="Где показывать">
        <Seg value={m.lyrics_position} onChange={(v) => patch({ lyrics_position: v })} options={[{ id: "bottom-left", label: "Снизу слева" }, { id: "bottom-center", label: "Снизу по центру" }, { id: "center", label: "По центру" }]} />
      </SettingRow>
      <SettingRow title="Размер текста">
        <div style={{ width: 220 }}><Slider value={m.lyrics_size} min={20} max={64} onChange={(v) => patch({ lyrics_size: v })} suffix=" px" /></div>
      </SettingRow>
      <SettingRow title="Сдвиг текста" desc="Если строки спешат или опаздывают.">
        <div style={{ width: 220 }}><Slider value={m.lyrics_offset_ms} min={-3000} max={3000} step={100} onChange={(v) => patch({ lyrics_offset_ms: v })} suffix=" мс" /></div>
      </SettingRow>
    </div>
  );
}

export function WeatherSettings() {
  const [w, patch] = useSection("weather");
  const weather = useApp((s) => s.weather);
  const [q, setQ] = useState("");
  const [res, setRes] = useState<Place[]>([]);
  const [busy, setBusy] = useState(false);
  const search = useDebounced(async (text: string) => {
    if (text.trim().length < 2) return setRes([]);
    setBusy(true);
    try {
      setRes(await api.geoSearch(text));
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(false);
    }
  }, 400);
  return (
    <div>
      <Head title="Погода" sub="Open-Meteo, без ключа. В сеть уходят только координаты выбранного города." />
      <SettingRow title="Показывать погоду">
        <Toggle on={w.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Город" desc={w.city ? `Сейчас: ${w.city} (${w.lat.toFixed(2)}, ${w.lon.toFixed(2)})` : "Не выбран"}>
        <div style={{ width: 300, position: "relative" }}>
          <input className="input" placeholder="Начни вводить название" value={q} onChange={(e) => (setQ(e.target.value), search(e.target.value))} />
          {busy && <span className="spin" style={{ position: "absolute", right: 10, top: 9 }}><L name="RefreshCw" size={15} /></span>}
          {res.length > 0 && (
            <div className="dropdown glass">
              {res.map((p, i) => (
                <button
                  key={i}
                  onClick={() => {
                    patch({ city: p.name, lat: p.lat, lon: p.lon });
                    setRes([]);
                    setQ("");
                  }}
                >
                  <span>{p.name}</span>
                  <span className="dim" style={{ fontSize: 12 }}>{[p.admin, p.country].filter(Boolean).join(", ")}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </SettingRow>
      <SettingRow title="Единицы">
        <Seg value={w.units} onChange={(v) => patch({ units: v })} options={[{ id: "c", label: "°C" }, { id: "f", label: "°F" }]} />
      </SettingRow>
      <SettingRow title="Обновлять раз в">
        <div style={{ width: 220 }}><Slider value={w.refresh_min} min={5} max={120} step={5} onChange={(v) => patch({ refresh_min: v })} suffix=" мин" /></div>
      </SettingRow>
      {weather && (
        <div className="tile now-playing">
          <L name={weatherInfo(weather.code, weather.is_day).icon} size={28} />
          <div className="grow">
            <div style={{ fontWeight: 600 }}>{Math.round(weather.temp)}° · {weatherInfo(weather.code).label}</div>
            <div className="dim" style={{ fontSize: 12 }}>обновлено {new Date(weather.updated_at * 1000).toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" })}</div>
          </div>
          <button className="btn small" onClick={() => api.weatherRefresh()}><L name="RefreshCw" size={14} /> Обновить</button>
        </div>
      )}
    </div>
  );
}

export function About() {
  const [info, setInfo] = useState<{ version: string; config_dir: string; data_dir: string } | null>(null);
  useEffect(() => {
    api.appInfo().then(setInfo);
  }, []);
  return (
    <div>
      <Head title="О программе" />
      <div className="tile" style={{ padding: 18, display: "flex", gap: 16, alignItems: "center" }}>
        <div className="about-logo"><Icon icon="lucide:Command" size={34} /></div>
        <div>
          <div style={{ fontWeight: 650, fontSize: 18 }}>ShellPlus {info?.version}</div>
          <div className="dim">Надстройка над Windows на Rust и Tauri 2</div>
        </div>
      </div>
      <div className="col" style={{ marginTop: 14, gap: 6, fontSize: 13 }}>
        <div><span className="dim">Настройки: </span><span className="mono">{info?.config_dir}</span></div>
        <div><span className="dim">Кэш и логи: </span><span className="mono">{info?.data_dir}</span></div>
      </div>
      <MemoryInfo />
      <Updates />
      <div className="dim" style={{ fontSize: 12.5, marginTop: 14, lineHeight: 1.5 }}>
        Тексты песен — LRCLIB, погода — Open-Meteo. Других данных программа никуда не отправляет.
      </div>
    </div>
  );
}

function MemoryInfo() {
  const [m, setM] = useState<{ total: number; main: number; webview: number; processes: number } | null>(null);
  useEffect(() => {
    if (!inTauri) return setM({ total: 182e6, main: 34e6, webview: 148e6, processes: 6 });
    const load = () => invoke<{ total: number; main: number; webview: number; processes: number }>("mem_usage").then(setM).catch(() => {});
    load();
    const t = setInterval(load, 3000);
    return () => clearInterval(t);
  }, []);
  const mb = (n: number) => `${Math.round(n / 1024 / 1024)} МБ`;
  return (
    <>
      <div className="group-title">Сколько занимает</div>
      <SettingRow title={m ? mb(m.total) : "…"} desc={m ? `Ядро на Rust: ${mb(m.main)}, окна интерфейса (WebView2, ${m.processes - 1} процессов): ${mb(m.webview)}. Обновляется каждые 3 секунды. Меньше памяти — выключить ненужные модули и живые обои.` : ""}>
        <L name="MemoryStick" size={20} />
      </SettingRow>
    </>
  );
}

function Updates() {
  const [g, patch] = useSection("general");
  const [state, setState] = useState<"idle" | "checking" | "done">("idle");
  const [info, setInfo] = useState<import("../../lib/ipc").UpdateInfo | null>(null);
  const check = async () => {
    setState("checking");
    try {
      setInfo(await api.updateCheck());
    } catch {
      setInfo(null);
    }
    setState("done");
  };
  return (
    <div style={{ marginTop: 16 }}>
      <SettingRow title="Проверять обновления при запуске" desc="ShellPlus смотрит манифест по адресу ниже и сообщает, если вышла новее версия. Скачивание и установку делаешь ты сам.">
        <Toggle on={g.auto_update_check !== false} onChange={(v) => patch({ auto_update_check: v })} />
      </SettingRow>
      <SettingRow title="Адрес обновлений" desc="Ссылка на update.json (https). Можно оставить GitHub или указать свой сервер.">
        <input className="input mono" style={{ width: 340 }} value={g.update_url ?? ""} onChange={(e) => patch({ update_url: e.target.value })} placeholder="https://…/update.json" />
      </SettingRow>
      <div className="row" style={{ gap: 10, alignItems: "center", marginTop: 4 }}>
        <button className="btn" onClick={check} disabled={state === "checking" || !inTauri}>
          {state === "checking" ? "Проверяю…" : "Проверить сейчас"}
        </button>
        {state === "done" && info && (
          info.error ? (
            <span className="dim">Не вышло проверить: {info.error}</span>
          ) : info.newer ? (
            <span className="row" style={{ gap: 8, alignItems: "center" }}>
              <span>Доступна версия {info.latest}.</span>
              {info.url && <button className="btn small" onClick={() => api.updateOpen(info.url).catch(() => {})}>Открыть загрузку</button>}
            </span>
          ) : (
            <span className="dim">У тебя последняя версия ({info.current}).</span>
          )
        )}
      </div>
      {state === "done" && info && !info.error && info.newer && info.notes && (
        <div className="dim" style={{ fontSize: 12.5, marginTop: 8, whiteSpace: "pre-wrap" }}>{info.notes}</div>
      )}
    </div>
  );
}

type MmStatus = { monitors: number; changed: boolean; needs_restart: boolean };

export function DockSettings() {
  const [d, patch] = useSection("dock");
  const [mm, setMm] = useState<MmStatus | null>(null);
  const [restarting, setRestarting] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const load = () => invoke<MmStatus>("taskbar_mm_status").then(setMm).catch(() => {});
    load();
    const t = setInterval(load, 2000);
    return () => clearInterval(t);
  }, []);
  return (
    <div>
      <Head title="Док" sub="Панель в духе macOS поверх обычной панели задач. Закреплённые и запущенные программы, увеличение под курсором." />
      <SettingRow title="Показывать док">
        <Toggle on={d.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Показывать запущенные программы">
        <Toggle on={d.show_running} onChange={(v) => patch({ show_running: v })} />
      </SettingRow>
      <SettingRow title="Прятать, когда окно касается дока" desc="Выезжает обратно, если подвести мышь к нижнему краю.">
        <Toggle on={d.autohide} onChange={(v) => patch({ autohide: v })} />
      </SettingRow>
      <SettingRow title="Размер значков">
        <div style={{ width: 220 }}><Slider value={d.icon_size} min={32} max={72} onChange={(v) => patch({ icon_size: v })} suffix=" px" /></div>
      </SettingRow>
      <SettingRow title="Увеличение под курсором">
        <div style={{ width: 220 }}><Slider value={d.magnify} min={1} max={2} step={0.05} onChange={(v) => patch({ magnify: v })} suffix="×" /></div>
      </SettingRow>
      <SettingRow title="Скрыть панель задач Windows" desc="Панель прячется на всех мониторах и возвращается как была при выходе из программы, при выключении этой галочки и после сбоя.">
        <Toggle on={d.hide_taskbar} onChange={(v) => patch({ hide_taskbar: v })} />
      </SettingRow>
      {(mm?.monitors ?? 1) > 1 && (
        <SettingRow
          title="Убрать панель со второго монитора"
          desc="Пока панель задач спрятана, ShellPlus выключает в Windows настройку «Показывать панель задач на всех дисплеях» (Параметры → Персонализация → Панель задач → Поведение панели задач), и второй панели просто нет. При выключении этой галочки, при выходе из ShellPlus и после сбоя прежнее значение возвращается."
        >
          <Toggle on={d.mm_off !== false} onChange={(v) => patch({ mm_off: v })} />
        </SettingRow>
      )}
      {mm?.needs_restart && (
        <SettingRow title="Нужно перезапустить Проводник" desc="Windows не подхватила настройку сразу, вторая панель ещё на месте. Перезапуск Проводника займёт пару секунд: панель задач и рабочий стол мигнут, открытые окна Проводника закроются, остальные программы останутся.">
          <button className="btn" disabled={restarting} onClick={() => { setRestarting(true); invoke("restart_explorer").catch(() => {}).finally(() => setRestarting(false)); }}>
            {restarting ? "Перезапускаю…" : "Перезапустить Проводник"}
          </button>
        </SettingRow>
      )}
      <SettingRow title="Кнопка «Пуск» слева" desc="Открывает поиск программ ShellPlus или настоящее меню «Пуск» Windows. Правый клик всегда открывает меню Windows.">
        <Toggle on={d.show_start !== false} onChange={(v) => patch({ show_start: v })} />
      </SettingRow>
      {d.show_start !== false && (
        <SettingRow title="Что открывает «Пуск»">
          <Seg value={d.start_launcher !== false ? "own" : "win"} onChange={(v) => patch({ start_launcher: v === "own" })} options={[{ id: "own", label: "Поиск ShellPlus" }, { id: "win", label: "Пуск Windows" }]} />
        </SettingRow>
      )}
      <SettingRow title="Превью окон" desc="Наведи на значок открытой программы — над ним появятся живые миниатюры её окон. Свёрнутые окна показываются значком.">
        <Toggle on={d.previews !== false} onChange={(v) => patch({ previews: v })} />
      </SettingRow>
      <SettingRow title="Системная зона справа" desc="Значки трея, язык ввода, сеть, громкость, часы с календарём. Кнопка со стрелкой на время показывает настоящий трей Windows: там значки других программ работают, как обычно.">
        <Toggle on={d.show_system !== false} onChange={(v) => patch({ show_system: v })} />
      </SettingRow>
      {d.show_system !== false && (
        <SettingRow title="Секунды на часах">
          <Toggle on={!!d.show_seconds} onChange={(v) => patch({ show_seconds: v })} />
        </SettingRow>
      )}
      <div className="group-title">Закреплённые программы</div>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px" }}>Запущенную программу можно закрепить правым кликом по ней в доке. Порядок меняется перетаскиванием прямо в доке.</div>
      <PinnedApps apps={d.pinned} onChange={(a) => patch({ pinned: a })} />
    </div>
  );
}

export function WidgetsSettings() {
  const [w, patch] = useSection("widgets");
  return (
    <div>
      <Head title="Виджеты" sub="Плитки на рабочем столе: под обычными окнами, над обоями. Клики между плитками проходят на рабочий стол." />
      <SettingRow title="Показывать виджеты">
        <Toggle on={w.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Стиль">
        <Seg value={w.style} onChange={(v) => patch({ style: v })} options={[{ id: "glass", label: "Стекло" }, { id: "dots", label: "Точечная матрица" }]} />
      </SettingRow>
      <SettingRow title="Режим правки" desc="Виджеты двигаются по сетке, меняют размер 1×1, 2×1, 2×2, добавляются и убираются прямо на рабочем столе.">
        <button className="btn primary" disabled={!w.enabled} onClick={() => patch({ edit: !w.edit })}>
          <L name="LayoutGrid" size={15} /> {w.edit ? "Закончить правку" : "Расставить виджеты"}
        </button>
      </SettingRow>
      <div className="dim" style={{ fontSize: 12.5, margin: "10px 4px" }}>На плитке «Точечный значок» нажми на сам значок, чтобы сменить его: глаз, сердце, смайлик, планета.</div>
      <TileOptions />
    </div>
  );
}

function freeSpot(items: GridBlock[], w: number, h: number): [number, number] {
  for (let y = 0; y < 8; y++)
    for (let x = 0; x < 12; x++) if (!items.some((b) => x < b.x + b.w && x + w > b.x && y < b.y + b.h && y + h > b.y)) return [x, y];
  return [0, 0];
}

function TileOptions() {
  const [w, patch] = useSection("widgets");
  const media = useApp((s) => s.media);
  const weather = useApp((s) => s.weather);
  const items = w.items;
  const set = (id: string, p: Record<string, unknown>) => patch({ items: items.map((x) => (x.id === id ? { ...x, ...p } : x)) });
  const addCustom = () => {
    const [x, y] = freeSpot(items, 2, 1);
    patch({ items: [...items, { id: "custom" + Date.now().toString(36), kind: "custom", x, y, w: 2, h: 1, template: "{greeting}!\n{time} · {temp} {city}", size: 20, align: "left" }] });
  };
  const editable = items.filter((b) => ["countdown", "photo", "worldclock", "custom"].includes(b.kind));
  return (
    <>
      <div className="group-title">Конструктор и настройка плиток</div>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px" }}>Свой виджет — это текст с подстановками: время, погода, трек, нагрузка, дни до даты. Размер, цвет и выравнивание настраиваются здесь, место и размер плитки — в режиме правки на рабочем столе.</div>
      <button className="btn" onClick={addCustom} disabled={!w.enabled}><L name="WandSparkles" size={15} /> Добавить свой виджет</button>
      {editable.length === 0 && <div className="dim" style={{ fontSize: 12.5, margin: "10px 4px" }}>Плиток с настройками пока нет: добавь «Свой виджет», «Обратный отсчёт», «Фото» или «Мировое время».</div>}
      {editable.map((b) => (
        <div key={b.id} className="tile" style={{ padding: 12, marginTop: 10 }}>
          <div className="row" style={{ gap: 8, marginBottom: 8 }}>
            <b>{({ countdown: "Обратный отсчёт", photo: "Фото", worldclock: "Мировое время", custom: "Свой виджет" } as Record<string, string>)[b.kind]}</b>
            <span className="spacer" />
            <button className="btn small ghost danger" onClick={() => patch({ items: items.filter((x) => x.id !== b.id) })}><L name="Trash2" size={14} /></button>
          </div>
          {b.kind === "countdown" && (
            <div className="row" style={{ gap: 8 }}>
              <input className="input" placeholder="До Нового года" value={(b.title as string) ?? ""} onChange={(e) => set(b.id, { title: e.target.value })} />
              <input className="input" type="datetime-local" value={(b.date as string) ?? ""} onChange={(e) => set(b.id, { date: e.target.value })} />
            </div>
          )}
          {b.kind === "photo" && (
            <div className="row" style={{ gap: 8 }}>
              <input className="input mono grow" value={(b.path as string) ?? ""} onChange={(e) => set(b.id, { path: e.target.value })} />
              <button className="btn small" onClick={async () => {
                if (!inTauri) return;
                const p = await openDialog({ filters: [{ name: "Картинки", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"] }] });
                if (typeof p === "string") set(b.id, { path: p });
              }}>Обзор</button>
            </div>
          )}
          {b.kind === "worldclock" && (
            <div className="chips">
              {WORLD_ZONES.map((z) => {
                const cur = (b.zones as string[]) ?? ["Europe/Moscow", "Europe/London", "America/New_York"];
                const on = cur.includes(z.tz);
                return <button key={z.tz} className={"chip" + (on ? " on" : "")} onClick={() => set(b.id, { zones: on ? cur.filter((x) => x !== z.tz) : [...cur, z.tz].slice(-4) })}>{z.label}</button>;
              })}
            </div>
          )}
          {b.kind === "custom" && (
            <div className="col" style={{ gap: 8 }}>
              <textarea className="input mono" rows={3} value={(b.template as string) ?? ""} onChange={(e) => set(b.id, { template: e.target.value })} />
              <div className="chips">
                {TEMPLATE_TOKENS.map((t) => (
                  <button key={t.token} className="chip" title={t.desc} onClick={() => set(b.id, { template: ((b.template as string) ?? "") + t.token })}>{t.token}</button>
                ))}
              </div>
              <div className="row" style={{ gap: 10, flexWrap: "wrap" }}>
                <div style={{ width: 200 }}><Slider value={(b.size as number) ?? 22} min={11} max={64} onChange={(v) => set(b.id, { size: v })} suffix=" px" /></div>
                <Seg value={(b.align as string) ?? "left"} onChange={(v) => set(b.id, { align: v })} options={[{ id: "left", label: "Слева" }, { id: "center", label: "Центр" }, { id: "right", label: "Справа" }]} />
                <label className="row" style={{ gap: 6, fontSize: 13 }}><Toggle on={!!b.bold} onChange={(v) => set(b.id, { bold: v })} /> Жирный</label>
                <input type="color" value={(b.color as string) || "#ffffff"} onChange={(e) => set(b.id, { color: e.target.value })} />
              </div>
              <div className="tile" style={{ padding: 12, whiteSpace: "pre-wrap", fontSize: Math.min(28, (b.size as number) ?? 22), textAlign: ((b.align as string) ?? "left") as "left", fontWeight: b.bold ? 700 : 500, color: (b.color as string) || undefined }}>
                {renderTemplate((b.template as string) ?? "", { now: new Date(), media, weather, stats: null })}
              </div>
            </div>
          )}
        </div>
      ))}
    </>
  );
}

export function ToolsSettings() {
  const [sh, patchShot] = useSection("screenshots");
  const [cb, patchClip] = useSection("clipboard");
  const [g, patchG] = useSection("general");
  const servers = useApp((s) => s.config?.servers.list ?? []);
  return (
    <div>
      <Head title="Скриншоты и буфер обмена" />
      <div className="group-title">Проводник</div>
      <SettingRow title="Открывать папки в проводнике ShellPlus" desc="Касается только папок, которые открывает сама ShellPlus: из колеса, дока и меню в трее. Обычный проводник Windows и его настройки не меняются.">
        <Toggle on={g.own_explorer !== false} onChange={(v) => patchG({ own_explorer: v })} />
      </SettingRow>
      <SettingRow title="Открыть проводник">
        <button className="btn small" onClick={() => api.openWindow("explorer")}>Открыть</button>
      </SettingRow>
      <div className="group-title">Скриншоты</div>
      <SettingRow title="Хоткей скриншота области" desc="Затемнение экрана, выделение области или клик по окну, затем пометки: стрелка, рамка, текст, маркер, размытие, номерки.">
        <div style={{ width: 220 }}>
          <HotkeyInput value={g.hotkeys?.screenshot ?? ""} onChange={(v) => patchG({ hotkeys: { ...g.hotkeys, screenshot: v } })} />
        </div>
      </SettingRow>
      <SettingRow title="Папка для сохранения" desc="Пусто — «Изображения\\ShellPlus».">
        <div className="row" style={{ gap: 6, width: 320 }}>
          <input className="input mono" value={sh.folder} onChange={(e) => patchShot({ folder: e.target.value })} />
          <button className="btn small" onClick={async () => { if (!inTauri) return; const p = await openDialog({ directory: true }); if (typeof p === "string") patchShot({ folder: p }); }}>Обзор</button>
        </div>
      </SettingRow>
      <SettingRow title="Загрузка на свой сервер" desc="Кнопка «Загрузить» отправит картинку по SFTP и положит ссылку в буфер.">
        <select className="input" style={{ width: 220 }} value={sh.upload_server} onChange={(e) => patchShot({ upload_server: e.target.value })}>
          <option value="">— не загружать —</option>
          {servers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
        </select>
      </SettingRow>
      {sh.upload_server && (
        <>
          <SettingRow title="Папка на сервере">
            <input className="input mono" style={{ width: 320 }} placeholder="/var/www/shots" value={sh.upload_dir} onChange={(e) => patchShot({ upload_dir: e.target.value })} />
          </SettingRow>
          <SettingRow title="Адрес папки в интернете" desc="Ссылка = этот адрес + имя файла.">
            <input className="input mono" style={{ width: 320 }} placeholder="https://example.com/shots" value={sh.upload_url} onChange={(e) => patchShot({ upload_url: e.target.value })} />
          </SettingRow>
        </>
      )}
      <div className="group-title">История буфера обмена</div>
      <SettingRow title="Сохранять историю" desc="Пароли из менеджеров паролей не сохраняются: Windows помечает их особым форматом.">
        <Toggle on={cb.enabled} onChange={(v) => patchClip({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Хоткей истории">
        <div style={{ width: 220 }}>
          <HotkeyInput value={g.hotkeys?.clipboard ?? ""} onChange={(v) => patchG({ hotkeys: { ...g.hotkeys, clipboard: v } })} />
        </div>
      </SettingRow>
      <SettingRow title="Сколько записей хранить">
        <div style={{ width: 220 }}><Slider value={cb.max_items} min={20} max={500} step={10} onChange={(v) => patchClip({ max_items: v })} /></div>
      </SettingRow>
      <SettingRow title="Сохранять картинки">
        <Toggle on={cb.save_images} onChange={(v) => patchClip({ save_images: v })} />
      </SettingRow>
    </div>
  );
}

const SHADER_NAMES: { id: string; label: string }[] = [
  { id: "waves", label: "Волны" },
  { id: "aurora", label: "Сияние" },
  { id: "particles", label: "Частицы" },
  { id: "grid", label: "Сетка" },
];

export function WallpaperSettings() {
  const [wp, patch] = useSection("wallpaper");
  const pick = async () => {
    if (!inTauri) return;
    const filters =
      wp.kind === "video"
        ? [{ name: "Видео", extensions: ["mp4", "webm", "mkv", "mov"] }]
        : wp.kind === "image"
          ? [{ name: "Картинки", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"] }]
          : [{ name: "Веб-страница", extensions: ["html", "htm"] }];
    const p = await openDialog({ filters });
    if (typeof p === "string") patch({ path: p });
  };
  return (
    <div>
      <Head title="Живые обои" />
      <SettingRow title="Включить" desc="Окно встаёт за иконками рабочего стола. Отключение возвращает обычные обои Windows.">
        <Toggle on={wp.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Что показывать">
        <Seg
          value={wp.kind}
          onChange={(v) => patch({ kind: v })}
          options={[
            { id: "video", label: "Видео" },
            { id: "image", label: "Картинка" },
            { id: "shader", label: "Шейдер" },
            { id: "html", label: "Страница" },
            { id: "visualizer", label: "Визуализатор" },
            ...(wp.we && wp.kind === "scene" ? [{ id: "scene" as const, label: "Сцена WE" }] : []),
          ]}
        />
      </SettingRow>
      {wp.kind === "visualizer" ? (
        <>
          <SettingRow title="Фон" desc="«Обложка» — размытая обложка текущего трека.">
            <Seg value={wp.visualizer_bg ?? "cover"} onChange={(v) => patch({ visualizer_bg: v })} options={[{ id: "cover", label: "Обложка" }, { id: "accent", label: "Цвет акцента" }, { id: "dark", label: "Тёмный" }]} />
          </SettingRow>
          <div className="vis-gallery">
            {VIS_STYLES.map((v) => (
              <button key={v.id} className={"vis-card tile" + ((wp.visualizer_style ?? "circle") === v.id ? " on" : "")} onClick={() => patch({ visualizer_style: v.id })}>
                <div className="vis-prev"><Visualizer who="island" style={v.id} bars={24} fps={20} /></div>
                <span>{v.name}</span>
              </button>
            ))}
          </div>
        </>
      ) : wp.kind === "scene" ? null : wp.kind === "shader" ? (
        <SettingRow title="Шейдер" desc="Реагирует на курсор и цвет акцента.">
          <Seg value={wp.shader} onChange={(v) => patch({ shader: v })} options={SHADER_NAMES} />
        </SettingRow>
      ) : (
        <SettingRow title="Файл" desc={wp.kind === "html" ? "Локальная HTML-страница. Скрипты в ней работают в песочнице." : "Видео играет по кругу без звука, если звук не включён ниже."}>
          <div className="row" style={{ gap: 6, width: 360 }}>
            <input className="input mono" value={wp.path} onChange={(e) => patch({ path: e.target.value })} />
            <button className="btn small" onClick={pick}>Обзор</button>
          </div>
        </SettingRow>
      )}
      {(wp.kind === "shader" || wp.kind === "scene" || wp.kind === "visualizer") && (
        <SettingRow title="Кадров в секунду" desc="Меньше — тише вентилятор.">
          <Seg value={wp.fps} onChange={(v) => patch({ fps: v })} options={[{ id: 15, label: "15" }, { id: 30, label: "30" }, { id: 60, label: "60" }]} />
        </SettingRow>
      )}
      {wp.kind === "video" && (
        <SettingRow title="Звук видео">
          <Toggle on={!wp.mute} onChange={(v) => patch({ mute: !v })} />
        </SettingRow>
      )}
      <WeImport />
      <div className="group-title">Пауза</div>
      <SettingRow title="Во время игр и полноэкранных окон">
        <Toggle on={wp.pause_fullscreen} onChange={(v) => patch({ pause_fullscreen: v })} />
      </SettingRow>
      <SettingRow title="Когда стол закрыт развёрнутым окном">
        <Toggle on={wp.pause_covered} onChange={(v) => patch({ pause_covered: v })} />
      </SettingRow>
      <SettingRow title="От батареи">
        <Toggle on={wp.pause_battery} onChange={(v) => patch({ pause_battery: v })} />
      </SettingRow>
      <SettingRow title="Пульсировать в такт музыке" desc="Только для шейдеров, пока играет трек.">
        <Toggle on={wp.react_to_music} onChange={(v) => patch({ react_to_music: v })} />
      </SettingRow>
    </div>
  );
}

export function MascotSettings() {
  const [m, patch] = useSection("mascot");
  const pick = async () => {
    if (!inTauri) return;
    const filters = m.kind === "vrm" ? [{ name: "Модель VRM", extensions: ["vrm"] }] : [{ name: "Картинка", extensions: ["png", "gif", "webp", "apng"] }];
    const p = await openDialog({ filters });
    if (typeof p === "string") patch({ model: p });
  };
  return (
    <div>
      <Head title="Маскот" />
      <SettingRow title="Показывать маскота" desc="Гуляет по панели задач и по верхним краям окон. Его можно схватить мышью и бросить, клик — прыжок, правая кнопка — меню.">
        <Toggle on={m.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Вид">
        <Seg value={m.kind} onChange={(v) => patch({ kind: v })} options={[{ id: "vrm", label: "3D-модель VRM" }, { id: "sprite", label: "Картинка" }]} />
      </SettingRow>
      <SettingRow
        title={m.kind === "vrm" ? "Файл модели .vrm" : "Картинка персонажа"}
        desc={m.kind === "vrm" ? "Модель можно сделать в VRoid Studio или скачать на VRoid Hub. Без файла показывается встроенный персонаж." : "PNG или GIF с прозрачным фоном. Без файла показывается встроенный персонаж."}
      >
        <div className="row" style={{ gap: 6, width: 360 }}>
          <input className="input mono" value={m.model} onChange={(e) => patch({ model: e.target.value })} />
          <button className="btn small" onClick={pick}>Обзор</button>
        </div>
      </SettingRow>
      <SettingRow title="Размер">
        <div style={{ width: 220 }}><Slider value={m.scale} min={0.5} max={2.5} step={0.1} onChange={(v) => patch({ scale: v })} /></div>
      </SettingRow>
      <SettingRow title="Скорость ходьбы">
        <div style={{ width: 220 }}><Slider value={m.walk_speed} min={0.3} max={3} step={0.1} onChange={(v) => patch({ walk_speed: v })} /></div>
      </SettingRow>
      <SettingRow title="Залезать на окна">
        <Toggle on={m.climb_windows} onChange={(v) => patch({ climb_windows: v })} />
      </SettingRow>
      <SettingRow title="Выглядывать из-за края экрана">
        <Toggle on={m.peek} onChange={(v) => patch({ peek: v })} />
      </SettingRow>
      <SettingRow title="Кадров в секунду" desc="В движении и в покое. Меньше — тише вентилятор.">
        <div className="row" style={{ gap: 8 }}>
          <Seg value={m.fps_active} onChange={(v) => patch({ fps_active: v })} options={[{ id: 20, label: "20" }, { id: 30, label: "30" }, { id: 60, label: "60" }]} />
          <Seg value={m.fps_idle} onChange={(v) => patch({ fps_idle: v })} options={[{ id: 5, label: "5" }, { id: 10, label: "10" }, { id: 20, label: "20" }]} />
        </div>
      </SettingRow>
    </div>
  );
}

const WE_SKIPPED: Record<string, string> = {
  effects: "эффектов",
  fullscreen_effects: "эффектов на весь экран",
  text: "текстовых слоёв (часы, дата)",
  scripts: "скриптов",
  sounds: "звуков",
  puppet: "анимаций «марионеткой»",
  particles: "систем частиц",
  lights: "источников света",
  textures: "текстур",
  images: "картинок",
  other: "прочих объектов",
};

function WeImport() {
  const [wp, patch] = useSection("wallpaper");
  const [busy, setBusy] = useState(false);
  const doImport = async () => {
    if (!inTauri) return;
    const dir = await openDialog({ directory: true, title: "Папка обоев Wallpaper Engine (где лежит project.json)" });
    if (typeof dir !== "string") return;
    setBusy(true);
    try {
      const r = await invoke<{ kind: "video" | "html" | "scene"; title: string; path: string; properties: Record<string, WeProp>; skipped: Record<string, number>; layers: number }>("we_import", { path: dir });
      await patch({
        enabled: true,
        kind: r.kind,
        path: r.path,
        we: r.kind === "scene" ? { title: r.title, properties: r.properties, values: {}, skipped: r.skipped, layers: r.layers } : null,
      });
      toast(`Обои «${r.title}» поставлены`, "info");
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };
  const we = wp.kind === "scene" ? wp.we : null;
  const props = Object.entries(we?.properties ?? {})
    .filter(([, p]) => ["bool", "combo", "slider", "color"].includes(p.type))
    .sort((a, b) => (a[1].order ?? 0) - (b[1].order ?? 0));
  const value = (k: string, p: WeProp) => (we?.values?.[k] !== undefined ? we.values[k] : p.value);
  const setValue = (k: string, v: unknown) => we && patch({ we: { ...we, values: { ...we.values, [k]: v } } });
  const skipped = Object.entries(we?.skipped ?? {}).filter(([, n]) => n > 0);
  const label = (t?: string, k?: string) => (!t || t.startsWith("ui_") ? (t === "ui_browse_properties_scheme_color" ? "Цвет темы" : k ?? "") : t);
  return (
    <>
      <div className="group-title">Wallpaper Engine</div>
      <SettingRow
        title="Импорт обоев (пробно)"
        desc="Выбери папку обоев из Wallpaper Engine, где лежит project.json. Видео и веб-обои ставятся как есть. Сцену ShellPlus распакует и нарисует упрощённо: слои, параллакс, частицы, волны, рябь, течение воды и покачивание."
      >
        <button className="btn small" disabled={busy} onClick={doImport}>{busy ? "Распаковываю…" : "Выбрать папку"}</button>
      </SettingRow>
      {we && (
        <>
          <SettingRow title={we.title} desc={`Слоёв: ${we.layers}.${skipped.length ? " Пропущено: " + skipped.map(([k, n]) => `${n} ${WE_SKIPPED[k] ?? k}`).join(", ") + "." : ""}`}>
            <span className="dim">сцена</span>
          </SettingRow>
          {props.map(([k, p]) => (
            <SettingRow key={k} title={label(p.text, k)}>
              {p.type === "bool" ? (
                <Toggle on={!!value(k, p)} onChange={(v) => setValue(k, v)} />
              ) : p.type === "combo" ? (
                <select className="input" style={{ width: 220 }} value={String(value(k, p))} onChange={(e) => setValue(k, e.target.value)}>
                  {(p.options ?? []).map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
                </select>
              ) : p.type === "slider" ? (
                <div style={{ width: 220 }}><Slider value={Number(value(k, p))} min={p.min ?? 0} max={p.max ?? 100} step={p.step ?? 1} onChange={(v) => setValue(k, v)} /></div>
              ) : (
                <span className="dim">{String(value(k, p))}</span>
              )}
            </SettingRow>
          ))}
        </>
      )}
    </>
  );
}
