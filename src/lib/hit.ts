import { useEffect, useRef, type RefObject } from "react";
import { api, inTauri } from "./ipc";

/**
 * Сообщает ядру, где в прозрачном окне нарисовано что-то живое. В остальных местах
 * клики уходят сквозь окно на рабочий стол. Опрашивает размеры раз в 60 мс и шлёт
 * только изменения, так что анимации формы учитываются сами.
 */
export function useHitRects(refs: RefObject<HTMLElement | null>[], pad = 4, extra: number[][] = [], extendFirstDown = false) {
  const latest = useRef(refs);
  latest.current = refs;
  useEffect(() => {
    if (!inTauri) return;
    let last = "";
    const tick = () => {
      const rects: number[][] = [...extra];
      latest.current.forEach((r, i) => {
        const el = r.current;
        if (!el) return;
        const b = el.getBoundingClientRect();
        if (b.width < 1 || b.height < 1) return;
        // Для дока: зона тянется до нижнего края экрана, иначе курсор в щели под доком «уходит» из него.
        const h = i === 0 && extendFirstDown ? Math.max(b.height + pad * 2, window.innerHeight - (b.top - pad)) : b.height + pad * 2;
        rects.push([Math.floor(b.left - pad), Math.floor(b.top - pad), Math.ceil(b.width + pad * 2), Math.ceil(h)]);
      });
      const key = JSON.stringify(rects);
      if (key !== last) {
        last = key;
        api.setHitRects(rects).catch(() => {});
      }
    };
    tick();
    const t = setInterval(tick, 60);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pad, JSON.stringify(extra), extendFirstDown]);
}
