// Коды погоды WMO (Open-Meteo) → иконка и подпись.
export function weatherInfo(code: number, isDay = true): { icon: string; label: string } {
  if (code === 0) return { icon: isDay ? "Sun" : "Moon", label: "Ясно" };
  if (code === 1) return { icon: isDay ? "CloudSun" : "Moon", label: "Почти ясно" };
  if (code === 2) return { icon: isDay ? "CloudSun" : "Cloud", label: "Переменная облачность" };
  if (code === 3) return { icon: "Cloud", label: "Пасмурно" };
  if (code === 45 || code === 48) return { icon: "CloudFog", label: "Туман" };
  if (code >= 51 && code <= 57) return { icon: "CloudDrizzle", label: "Морось" };
  if (code >= 61 && code <= 67) return { icon: "CloudRain", label: code >= 65 ? "Сильный дождь" : "Дождь" };
  if (code >= 71 && code <= 77) return { icon: "CloudSnow", label: "Снег" };
  if (code >= 80 && code <= 82) return { icon: "CloudRain", label: "Ливень" };
  if (code === 85 || code === 86) return { icon: "Snowflake", label: "Снегопад" };
  if (code >= 95) return { icon: "CloudLightning", label: "Гроза" };
  return { icon: "Cloud", label: "—" };
}

export function windName(deg: number): string {
  const names = ["С", "СВ", "В", "ЮВ", "Ю", "ЮЗ", "З", "СЗ"];
  return names[Math.round((((deg % 360) + 360) % 360) / 45) % 8];
}

export function dayName(date: string): string {
  const d = new Date(date + "T12:00:00");
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return "Сегодня";
  return d.toLocaleDateString("ru-RU", { weekday: "short" });
}
