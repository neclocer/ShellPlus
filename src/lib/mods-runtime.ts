import { api, inTauri, on } from "./ipc";
import { mods as modsApi, type ModForTarget, type ModTarget } from "./mods";

interface Running {
  id: string;
  root: HTMLElement;
  style: HTMLStyleElement | null;
  cleanups: (() => void)[];
  unlisten: (() => void)[];
}

function makeApi(mod: ModForTarget, target: ModTarget, running: Running) {
  const has = (p: string) => mod.permissions.includes(p);
  const log = (...a: unknown[]) => api.log("info", `мод ${mod.id}: ` + a.map(String).join(" ")).catch(() => {});

  const onEvent = (event: string, cb: (data: unknown) => void) => {
    const allowed: Record<string, string> = { music: "media://state", weather: "weather://state", audio: "audio://level" };
    const perm: Record<string, string> = { music: "music", weather: "weather", audio: "music" };
    const real = allowed[event];
    if (!real) return log(`событие «${event}» не поддерживается`);
    if (!has(perm[event])) return log(`нет разрешения на «${event}»`);
    on<unknown>(real, cb).then((u) => running.unlisten.push(u));
  };

  return {
    id: mod.id,
    target,
    root: running.root,
    settings: mod.settings ?? {},
    css(text: string) {
      if (!running.style) {
        running.style = document.createElement("style");
        document.head.appendChild(running.style);
      }
      running.style.textContent += "\n" + text;
    },
    on: onEvent,
    log,
    onCleanup(fn: () => void) {
      running.cleanups.push(fn);
    },
    async fetch(url: string, init?: RequestInit) {
      if (!has("net")) {
        log("нет разрешения на сеть");
        throw new Error("нет разрешения на сеть");
      }
      return fetch(url, init);
    },
    saveSettings(next: Record<string, unknown>) {
      return modsApi.setSettings(mod.id, next).catch(() => {});
    },
  };
}

function run(mod: ModForTarget, target: ModTarget, host: HTMLElement): Running {
  const root = document.createElement("div");
  root.className = "sp-mod-root";
  root.dataset.mod = mod.id;
  host.appendChild(root);
  const running: Running = { id: mod.id, root, style: null, cleanups: [], unlisten: [] };
  const sp = makeApi(mod, target, running);
  try {
    const fn = new Function("shellplus", `"use strict";\n${mod.source}\n`);
    fn(sp);
  } catch (e) {
    api.log("error", `мод ${mod.id} упал при запуске: ${e}`).catch(() => {});
  }
  return running;
}

function teardown(r: Running) {
  for (const c of r.cleanups) {
    try {
      c();
    } catch {
    }
  }
  for (const u of r.unlisten) u();
  r.style?.remove();
  r.root.remove();
}

export function startMods(target: ModTarget): () => void {
  if (!inTauri) return () => {};
  const host = document.createElement("div");
  host.className = "sp-mods";
  host.dataset.target = target;
  document.body.appendChild(host);

  let running: Running[] = [];
  let gen = 0;

  const reload = async () => {
    const mine = ++gen;
    running.forEach(teardown);
    running = [];
    let list: ModForTarget[] = [];
    try {
      list = await modsApi.forTarget(target);
    } catch {
      return;
    }
    if (mine !== gen) return;
    running = list.map((m) => run(m, target, host));
  };

  reload();
  const unlistenP = on<string>("mods://changed", (t) => {
    if (!t || t === target) reload();
  });

  return () => {
    gen++;
    running.forEach(teardown);
    running = [];
    host.remove();
    unlistenP.then((u) => u());
  };
}
