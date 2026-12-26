import type { ReactNode } from "react";
import { ModsSettings } from "./mods";
import { ServersSettings } from "./servers";
import { LauncherSettings, ProfilesSettings, WindowsFilesSettings } from "./profiles";
import { TelegramSettings } from "./telegram";
import { DockSettings, ToolsSettings, WallpaperSettings, WidgetsSettings, MascotSettings } from "./sections";
import { About, Appearance, General, IslandSettings, MusicSettings, WeatherSettings, Welcome, WheelsSection } from "./sections";

export interface SectionDef {
  id: string;
  title: string;
  icon: string;
  render: () => ReactNode;
  group?: boolean;
  hidden?: boolean;
  soon?: boolean;
}

export const SECTIONS: SectionDef[] = [
  { id: "welcome", title: "Начало", icon: "Sparkles", render: () => <Welcome /> },
  { id: "appearance", title: "Вид и темы", icon: "Palette", render: () => <Appearance /> },
  { id: "general", title: "Общие", icon: "Settings2", render: () => <General /> },
  { id: "profiles", title: "Профили", icon: "Layers", render: () => <ProfilesSettings /> },
  { id: "g-modules", title: "Модули", icon: "", render: () => null, group: true },
  { id: "island", title: "Остров", icon: "PanelTop", render: () => <IslandSettings /> },
  { id: "wheels", title: "Круговые меню", icon: "Network", render: () => <WheelsSection /> },
  { id: "launcher", title: "Поиск (Alt+Space)", icon: "Search", render: () => <LauncherSettings /> },
  { id: "winfiles", title: "Окна и файлы", icon: "AppWindow", render: () => <WindowsFilesSettings /> },
  { id: "telegram", title: "Telegram", icon: "Send", render: () => <TelegramSettings /> },
  { id: "music", title: "Музыка", icon: "Music", render: () => <MusicSettings /> },
  { id: "weather", title: "Погода", icon: "CloudSun", render: () => <WeatherSettings /> },
  { id: "servers", title: "Серверы", icon: "Server", render: () => <ServersSettings /> },
  { id: "dock", title: "Док", icon: "PanelBottom", render: () => <DockSettings /> },
  { id: "widgets", title: "Виджеты", icon: "LayoutGrid", render: () => <WidgetsSettings /> },
  { id: "wallpaper", title: "Живые обои", icon: "Image", render: () => <WallpaperSettings /> },
  { id: "mascot", title: "Маскот", icon: "Smile", render: () => <MascotSettings /> },
  { id: "tools", title: "Скриншоты и буфер", icon: "Camera", render: () => <ToolsSettings /> },
  { id: "mods", title: "Моды", icon: "Puzzle", render: () => <ModsSettings /> },
  { id: "g-about", title: "Ещё", icon: "", render: () => null, group: true },
  { id: "about", title: "О программе", icon: "Info", render: () => <About /> },
];
