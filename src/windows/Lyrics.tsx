// Текст песни крупно поверх обоев: окно под обычными окнами, клики проходят насквозь.
import { AnimatePresence, motion } from "framer-motion";
import { useEffect } from "react";
import { api } from "../lib/ipc";
import { currentLineIndex, useLivePosition, useLyrics } from "../lib/media";
import { startStore, useApp } from "../lib/store";

export default function Lyrics() {
  const media = useApp((s) => s.media);
  const music = useApp((s) => s.config?.music);
  const fs = useApp((s) => s.fullscreen);
  useEffect(() => {
    startStore({ media: true }).then(() => api.windowReady());
  }, []);
  const lyr = useLyrics(media, !!music?.lyrics);
  const pos = useLivePosition(media, 12);
  const idx = currentLineIndex(lyr, pos, music?.lyrics_offset_ms ?? 0);
  if (!music || !media?.available || !lyr?.found || lyr.synced.length === 0 || fs.busy) return null;
  const size = music.lyrics_size || 34;
  const align = music.lyrics_position === "bottom-left" ? "flex-start" : "center";
  const lines = [-2, -1, 0, 1, 2].map((d) => ({ d, i: idx + d, text: lyr.synced[idx + d]?.text ?? "" }));
  return (
    <div className="lyrics-overlay" style={{ alignItems: align, ["--ls" as string]: `${size}px` }}>
      <AnimatePresence initial={false} mode="popLayout">
        {lines.map(({ d, i, text }) =>
          i >= 0 && i < lyr.synced.length ? (
            <motion.div
              key={i}
              layout
              className={"lo-line" + (d === 0 ? " now" : "")}
              initial={{ opacity: 0, y: 30 }}
              animate={{ opacity: d === 0 ? 1 : Math.max(0.12, 0.45 - Math.abs(d) * 0.12), y: 0, scale: d === 0 ? 1 : 0.86 }}
              exit={{ opacity: 0, y: -30 }}
              transition={{ type: "spring", stiffness: 260, damping: 30 }}
              style={{ transformOrigin: align === "center" ? "center" : "left center", textAlign: align === "center" ? "center" : "left" }}
            >
              {text || "♪"}
            </motion.div>
          ) : null,
        )}
      </AnimatePresence>
    </div>
  );
}
