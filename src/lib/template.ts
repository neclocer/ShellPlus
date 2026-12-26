import type { MediaState, Stats, Weather } from "./types";
import { weatherInfo } from "./weather";

export const TEMPLATE_TOKENS: { token: string; desc: string }[] = [
  { token: "{time}", desc: "время 14:05" },
  { token: "{seconds}", desc: "секунды" },
  { token: "{date}", desc: "дата 26 декабря" },
  { token: "{weekday}", desc: "день недели" },
  { token: "{year}", desc: "год" },
  { token: "{greeting}", desc: "доброе утро / день / вечер / ночи" },
  { token: "{temp}", desc: "температура" },
  { token: "{weather}", desc: "погода словами" },
  { token: "{city}", desc: "город" },
  { token: "{track}", desc: "название трека" },
  { token: "{artist}", desc: "исполнитель" },
  { token: "{cpu}", desc: "загрузка процессора, %" },
  { token: "{gpu}", desc: "загрузка видеокарты, %" },
  { token: "{ram}", desc: "занятая память, %" },
  { token: "{battery}", desc: "заряд, %" },
  { token: "{uptime}", desc: "сколько работает компьютер" },
  { token: "{days_to:2027-01-01}", desc: "дней до даты" },
];

export interface TemplateCtx {
  now: Date;
  media: MediaState | null;
  weather: Weather | null;
  stats: Stats | null;
}

function greeting(h: number) {
  if (h < 5) return "Доброй ночи";
  if (h < 12) return "Доброе утро";
  if (h < 18) return "Добрый день";
  return "Добрый вечер";
}

function uptime(s: number) {
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  return d > 0 ? `${d} д ${h} ч` : `${h} ч ${m} мин`;
}

export function renderTemplate(tpl: string, c: TemplateCtx): string {
  const { now, media, weather, stats } = c;
  const pct = (v: number | null | undefined) => (v == null ? "—" : String(Math.round(v)));
  return tpl.replace(/\{([a-z_]+)(?::([^}]*))?\}/g, (all, name: string, arg?: string) => {
    switch (name) {
      case "time":
        return now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
      case "seconds":
        return String(now.getSeconds()).padStart(2, "0");
      case "date":
        return now.toLocaleDateString("ru-RU", { day: "numeric", month: "long" });
      case "weekday":
        return now.toLocaleDateString("ru-RU", { weekday: "long" });
      case "year":
        return String(now.getFullYear());
      case "greeting":
        return greeting(now.getHours());
      case "temp":
        return weather ? `${Math.round(weather.temp)}°` : "—";
      case "weather":
        return weather ? weatherInfo(weather.code, weather.is_day).label : "—";
      case "city":
        return weather?.city ?? "—";
      case "track":
        return media?.available ? media.title : "—";
      case "artist":
        return media?.available ? media.artist : "—";
      case "cpu":
        return pct(stats?.cpu);
      case "gpu":
        return pct(stats?.gpu);
      case "ram":
        return stats ? pct((stats.mem_used / Math.max(1, stats.mem_total)) * 100) : "—";
      case "battery":
        return pct(stats?.battery);
      case "uptime":
        return stats?.uptime ? uptime(stats.uptime) : "—";
      case "days_to": {
        const t = arg ? new Date(arg) : null;
        if (!t || isNaN(t.getTime())) return "—";
        return String(Math.max(0, Math.ceil((t.getTime() - now.getTime()) / 86_400_000)));
      }
      default:
        return all;
    }
  });
}

export const WORLD_ZONES: { tz: string; label: string }[] = [
  { tz: "Europe/Moscow", label: "Москва" },
  { tz: "Europe/Amsterdam", label: "Амстердам" },
  { tz: "Europe/London", label: "Лондон" },
  { tz: "America/New_York", label: "Нью-Йорк" },
  { tz: "America/Los_Angeles", label: "Лос-Анджелес" },
  { tz: "Asia/Tokyo", label: "Токио" },
  { tz: "Asia/Dubai", label: "Дубай" },
  { tz: "Asia/Shanghai", label: "Пекин" },
];
