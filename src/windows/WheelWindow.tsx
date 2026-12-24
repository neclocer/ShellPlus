// Окно колеса: живёт скрытым, по хоткею ядро ставит его центром у курсора и показывает.
// Выбор — движением мыши к сектору и отпусканием клавиши, или кликом. Esc закрывает.
import { useCallback, useEffect, useRef, useState } from "react";
import { hitTest, RadialWheel } from "../components/RadialWheel";
import { api, on } from "../lib/ipc";
import { startStore, useApp } from "../lib/store";
import type { Wheel, WheelItem } from "../lib/types";

interface OpenState {
  wheel: Wheel;
  cx: number;
  cy: number;
  at: number;
}

export default function WheelWindow() {
  const wheels = useApp((s) => s.wheels);
  const [open, setOpen] = useState<OpenState | null>(null);
  const [hover, setHover] = useState<{ ring: number; index: number }>({ ring: 0, index: -1 });
  const [openSub, setOpenSub] = useState<number | null>(null);
  const subTimer = useRef<number | undefined>(undefined);
  const stateRef = useRef({ open, hover, openSub });
  stateRef.current = { open, hover, openSub };
  const wheelsRef = useRef(wheels);
  wheelsRef.current = wheels;

  useEffect(() => {
    startStore({ wheels: true });
    const un = [
      on<{ wheelId: string; cx: number; cy: number }>("wheel://open", ({ wheelId, cx, cy }) => {
        const w = wheelsRef.current.find((x) => x.id === wheelId);
        if (!w) return;
        setHover({ ring: 0, index: -1 });
        setOpenSub(null);
        setOpen({ wheel: w, cx, cy, at: Date.now() });
      }),
      on("wheel://release", () => release()),
    ];
    const blur = () => close();
    window.addEventListener("blur", blur);
    return () => {
      un.forEach((p) => p.then((f) => f()));
      window.removeEventListener("blur", blur);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const close = useCallback(() => {
    if (!stateRef.current.open) return;
    setOpen(null);
    api.wheelHide();
  }, []);

  const execute = (item: WheelItem | undefined) => {
    if (!item) return close();
    if (item.action.type === "submenu" || item.action.type === "none") return;
    setOpen(null);
    api.wheelRun(item.action).catch(() => {});
  };

  /** Клавишу хоткея отпустили: выполняем то, на что смотрит мышь. */
  const release = () => {
    const { open, hover, openSub } = stateRef.current;
    if (!open) return;
    // Быстрое нажатие-отпускание без движения — колесо остаётся открытым для клика.
    if (hover.ring === 0 && Date.now() - open.at < 350) return;
    const items = open.wheel.items;
    if (hover.ring === 1) {
      const it = items[hover.index];
      if (it?.action.type === "submenu") return;
      return execute(it);
    }
    if (hover.ring === 2 && openSub !== null) return execute(items[openSub]?.children?.[hover.index]);
    close();
  };

  const onMove = (e: React.PointerEvent) => {
    if (!open) return;
    const h = hitTest(open.wheel.items, openSub, e.clientX - open.cx, e.clientY - open.cy);
    if (h.ring !== hover.ring || h.index !== hover.index) {
      setHover(h);
      clearTimeout(subTimer.current);
      if (h.ring === 1) {
        const it = open.wheel.items[h.index];
        if (it?.action.type === "submenu") {
          // Подменю раскрывается, если задержаться на секторе.
          subTimer.current = window.setTimeout(() => setOpenSub(h.index), 160);
        } else if (openSub !== null && h.index !== openSub) {
          subTimer.current = window.setTimeout(() => setOpenSub(null), 220);
        }
      }
    }
  };

  const onClick = (e: React.MouseEvent) => {
    if (!open) return;
    const h = hitTest(open.wheel.items, openSub, e.clientX - open.cx, e.clientY - open.cy);
    if (h.ring === 0) {
      if (open.wheel.items.length === 0) api.openWindow("editor", open.wheel.id);
      return close();
    }
    if (h.ring === 1) {
      const it = open.wheel.items[h.index];
      if (it?.action.type === "submenu") return setOpenSub(openSub === h.index ? null : h.index);
      return execute(it);
    }
    if (h.ring === 2 && openSub !== null) execute(open.wheel.items[openSub]?.children?.[h.index]);
  };

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
      // Цифры 1–9 выбирают сектор первого кольца.
      const n = parseInt(e.key, 10);
      if (open && n >= 1 && n <= 9) {
        const it = open.wheel.items[n - 1];
        if (it?.action.type === "submenu") setOpenSub(n - 1);
        else if (it) execute(it);
      }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, close]);

  if (!open) return null;
  // Колесо, привязанное к ещё не загруженной версии — берём свежую.
  const wheel = wheels.find((w) => w.id === open.wheel.id) ?? open.wheel;
  return (
    <div className="wheel-stage" onPointerMove={onMove} onClick={onClick} onContextMenu={(e) => (e.preventDefault(), close())} style={{ position: "fixed", inset: 0, cursor: "default" }}>
      <RadialWheel
        key={open.at}
        items={wheel.items}
        cx={open.cx}
        cy={open.cy}
        name={wheel.name}
        hover={hover}
        openSub={openSub}
        hint="Нажми, чтобы открыть редактор"
      />
    </div>
  );
}
