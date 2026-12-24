import { motion } from "framer-motion";
import { useEffect, useRef } from "react";
import { L } from "../../components/Icon";
import { api } from "../../lib/ipc";
import { currentLineIndex, useLivePosition, useLyrics } from "../../lib/media";
import { useApp } from "../../lib/store";
import { dayName, weatherInfo, windName } from "../../lib/weather";
import { Controls, Cover, Progress } from "./blocks";

export function LyricsList({ big = false, maxLines }: { big?: boolean; maxLines?: number }) {
  const media = useApp((s) => s.media);
  const music = useApp((s) => s.config?.music);
  const lyr = useLyrics(media, !!music?.lyrics);
  const pos = useLivePosition(media, 8);
  const idx = currentLineIndex(lyr, pos, music?.lyrics_offset_ms ?? 0);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = box.current?.querySelector<HTMLElement>(`[data-i="${idx}"]`);
    if (el && box.current) {
      const top = el.offsetTop - box.current.clientHeight * 0.38;
      box.current.scrollTo({ top, behavior: "smooth" });
    }
  }, [idx]);
  if (!music?.lyrics) return <div className="empty">Текст песни выключен в настройках</div>;
  if (!media?.available) return <div className="empty">Ничего не играет</div>;
  if (!lyr) return <div className="empty"><L name="AudioLines" size={22} /><div>Ищу текст…</div></div>;
  if (!lyr.found) return <div className="empty">Текст для этой песни не нашёлся</div>;
  if (lyr.synced.length === 0)
    return (
      <div className="lyrics-plain scroll" style={{ whiteSpace: "pre-wrap" }}>
        {lyr.plain}
      </div>
    );
  const lines = maxLines ? lyr.synced.slice(Math.max(0, idx - 2), Math.max(0, idx - 2) + maxLines) : lyr.synced;
  const base = maxLines ? Math.max(0, idx - 2) : 0;
  return (
    <div className={"lyrics-list" + (big ? " big" : "")} ref={box}>
      {lines.map((l, i) => {
        const real = base + i;
        const d = real - idx;
        return (
          <div
            key={real}
            data-i={real}
            className={"lyric-line" + (d === 0 ? " now" : d < 0 ? " past" : "")}
            onClick={() => api.mediaControl("seek", l.t)}
          >
            {l.text || "♪"}
          </div>
        );
      })}
    </div>
  );
}

export function MusicTab() {
  const media = useApp((s) => s.media);
  if (!media?.available) {
    return (
      <div className="empty" style={{ paddingTop: 80 }}>
        <L name="Disc3" size={36} />
        <div style={{ marginTop: 8 }}>Ничего не играет</div>
        <div className="dim" style={{ fontSize: 12.5 }}>Яндекс Музыка, Spotify, браузер, AIMP — подойдёт любой плеер, который видно в регуляторе громкости Windows</div>
      </div>
    );
  }
  return (
    <div className="music-tab">
      {media.cover && <img className="music-bg" src={media.cover} alt="" />}
      <div className="music-left">
        <motion.div key={media.track_key} initial={{ scale: 0.92, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} transition={{ type: "spring", stiffness: 300, damping: 24 }}>
          <Cover media={media} size={170} radius={18} />
        </motion.div>
        <div className="track-title big">{media.title}</div>
        <div className="dim ellipsis" style={{ textAlign: "center" }}>{media.artist}{media.album ? ` — ${media.album}` : ""}</div>
        <div style={{ width: "100%" }}><Progress media={media} /></div>
        <Controls media={media} big />
      </div>
      <div className="music-right">
        <LyricsList />
      </div>
    </div>
  );
}

export function WeatherTab() {
  const w = useApp((s) => s.weather);
  const cfg = useApp((s) => s.config?.weather);
  if (!cfg?.enabled) return <div className="empty">Погода выключена в настройках</div>;
  if (!w)
    return (
      <div className="empty" style={{ paddingTop: 70 }}>
        <L name="CloudSun" size={36} />
        <div style={{ margin: "8px 0 12px" }}>{cfg.lat === 0 && cfg.lon === 0 ? "Город не выбран" : "Загружаю погоду…"}</div>
        <button className="btn" onClick={() => api.openWindow("settings", "weather")}>Выбрать город</button>
      </div>
    );
  const info = weatherInfo(w.code, w.is_day);
  const unit = cfg.units === "f" ? "°F" : "°";
  return (
    <div className="weather-tab">
      <div className="row" style={{ gap: 18, alignItems: "flex-start" }}>
        <div className="tile weather-now">
          <div className="row" style={{ gap: 14 }}>
            <L name={info.icon} size={54} stroke={1.4} />
            <div>
              <div className="num" style={{ fontSize: 46, fontWeight: 650, lineHeight: 1 }}>{Math.round(w.temp)}{unit}</div>
              <div className="dim">ощущается как {Math.round(w.feels)}{unit}</div>
            </div>
          </div>
          <div style={{ marginTop: 10, fontWeight: 500 }}>{info.label}</div>
          <div className="dim" style={{ fontSize: 12.5 }}>{w.city}</div>
        </div>
        <div className="weather-stats">
          <div className="tile stat">
            <div className="label">Ветер</div>
            <div className="row" style={{ gap: 8 }}>
              <span style={{ transform: `rotate(${w.wind_dir + 180}deg)`, display: "inline-flex", transition: "transform .4s" }}>
                <L name="Navigation" size={18} />
              </span>
              <span className="num">{w.wind.toFixed(1)} м/с</span>
              <span className="dim">{windName(w.wind_dir)}</span>
            </div>
          </div>
          <div className="tile stat">
            <div className="label">Давление</div>
            <div className="num">{w.pressure} мм рт. ст.</div>
          </div>
          <div className="tile stat">
            <div className="label">Влажность</div>
            <div className="num">{Math.round(w.humidity)}%</div>
          </div>
        </div>
      </div>
      <div className="hourly scroll">
        {w.hourly.map((h, i) => (
          <div key={i} className="hour">
            <div className="dim num" style={{ fontSize: 12 }}>{i === 0 ? "Сейчас" : h.time}</div>
            <L name={weatherInfo(h.code, true).icon} size={20} />
            <div className="num">{Math.round(h.temp)}°</div>
          </div>
        ))}
      </div>
      <div className="daily">
        {w.daily.map((d) => (
          <div key={d.date} className="day">
            <span style={{ width: 70 }}>{dayName(d.date)}</span>
            <L name={weatherInfo(d.code).icon} size={18} />
            <span className="num dim">{Math.round(d.min)}°</span>
            <span className="num">{Math.round(d.max)}°</span>
          </div>
        ))}
      </div>
    </div>
  );
}

export function SoonTab({ icon, title, text }: { icon: string; title: string; text: string }) {
  return (
    <div className="empty" style={{ paddingTop: 80 }}>
      <L name={icon} size={34} />
      <div style={{ marginTop: 8, fontWeight: 600 }}>{title}</div>
      <div className="dim" style={{ fontSize: 12.5, maxWidth: 420, margin: "6px auto" }}>{text}</div>
    </div>
  );
}
