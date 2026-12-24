import { useEffect } from "react";
import { startMods } from "../lib/mods-runtime";
import type { ModTarget } from "../lib/mods";

/** Невидимый компонент: запускает включённые моды для этого окна и останавливает их при размонтировании. */
export function ModHost({ target }: { target: ModTarget }) {
  useEffect(() => startMods(target), [target]);
  return null;
}
