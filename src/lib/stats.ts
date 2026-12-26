import { useEffect, useState } from "react";
import { inTauri, invoke, on } from "./ipc";
import type { Stats } from "./types";

const demo: Stats = { cpu: 23, mem_used: 9.1e9, mem_total: 16e9, rx: 120_000, tx: 30_000, gpu: 41, cores: 8, disks: [{ name: "C:\\", total: 512e9, free: 180e9 }], battery: null, on_battery: false, uptime: 3600 * 5 };

export function useStats(active = true): Stats | null {
  const [s, setS] = useState<Stats | null>(inTauri ? null : demo);
  useEffect(() => {
    if (!active || !inTauri) return;
    invoke("stats_listen", { on: true }).catch(() => {});
    const un = on<Stats>("sys://stats", setS);
    return () => {
      un.then((f) => f());
      invoke("stats_listen", { on: false }).catch(() => {});
    };
  }, [active]);
  return s;
}
