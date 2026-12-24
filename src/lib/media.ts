import { useEffect, useState } from "react";
import { api } from "./ipc";
import { livePosition, useApp } from "./store";
import type { Lyrics, MediaState } from "./types";
import { dominantColor, useFrame } from "./util";

const lyricsCache = new Map<string, Lyrics>();

/** Текст песни для текущего трека (из LRCLIB через ядро, с кэшем). */
export function useLyrics(media: MediaState | null, enabled = true): Lyrics | null {
  const [lyr, setLyr] = useState<Lyrics | null>(null);
  // Длительность в ключе: когда плеер досылает её позже, запрос повторяется уже с ней.
  const key = media?.available ? media.track_key + (media.duration_ms > 0 ? "|d" : "") : "";
  useEffect(() => {
    if (!enabled || !media || !key) {
      setLyr(null);
      return;
    }
    const cached = lyricsCache.get(key);
    if (cached) {
      setLyr(cached);
      return;
    }
    setLyr(null);
    let alive = true;
    // Небольшая задержка: длительность трека в SMTC иногда приходит чуть позже названия.
    const t = setTimeout(() => {
      api
        .lyrics(media)
        .then((l) => {
          if (l.found) lyricsCache.set(key, l);
          if (alive) setLyr(l);
        })
        .catch(() => alive && setLyr({ found: false, synced: [], plain: null }));
    }, 600);
    return () => {
      alive = false;
      clearTimeout(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, enabled]);
  return lyr;
}

/** Позиция трека, обновляется ~10 раз в секунду, пока играет. */
export function useLivePosition(media: MediaState | null, fps = 10): number {
  useFrame(!!media?.playing, fps);
  return livePosition(media);
}

export function currentLineIndex(lyr: Lyrics | null, posMs: number, offsetMs = 0): number {
  if (!lyr || lyr.synced.length === 0) return -1;
  const p = posMs + offsetMs;
  let lo = 0, hi = lyr.synced.length - 1, ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lyr.synced[mid].t <= p) {
      ans = mid;
      lo = mid + 1;
    } else hi = mid - 1;
  }
  return ans;
}

/** Цвет акцента из обложки — ставится в общее состояние, тема подхватывает. */
export function useCoverAccent() {
  const cover = useApp((s) => s.media?.cover ?? null);
  useEffect(() => {
    if (!cover) {
      useApp.setState({ coverAccent: null });
      return;
    }
    dominantColor(cover).then((c) => useApp.setState({ coverAccent: c }));
  }, [cover]);
}
