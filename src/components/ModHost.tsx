import { useEffect } from "react";
import { startMods } from "../lib/mods-runtime";
import type { ModTarget } from "../lib/mods";

export function ModHost({ target }: { target: ModTarget }) {
  useEffect(() => startMods(target), [target]);
  return null;
}
