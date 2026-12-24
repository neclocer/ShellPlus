// Редактор колёс: паутина узлов на React Flow, панель свойств и живое превью колеса.
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  Background,
  BackgroundVariant,
  ConnectionMode,
  Controls,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  type Connection,
  type Edge,
  type Node,
  type NodeChangeset,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { L } from "../../components/Icon";
import { RadialWheel } from "../../components/RadialWheel";
import { HotkeyInput, TitleBar, toast, useConfirm } from "../../components/ui";
import { api, inTauri, on } from "../../lib/ipc";
import { startStore, useApp } from "../../lib/store";
import type { ActionType, Wheel, WheelItem } from "../../lib/types";
import { uid } from "../../lib/util";
import "./editor.css";
import {
  ACTION_TYPES,
  canConnect,
  center,
  clone,
  detach,
  find,
  HUB,
  HUB_SIZE,
  hubCenter,
  layoutMissing,
  newItem,
  problems,
  sortByAngle,
  walk,
} from "./graph";
import { ColorRow, ItemInspector } from "./Inspector";
import { edgeTypes, nodeTypes } from "./nodes";

const DND = "application/x-shellplus-node";

export default function EditorWindow() {
  return (
    <ReactFlowProvider>
      <Editor />
    </ReactFlowProvider>
  );
}

function Editor() {
  const wheels = useApp((s) => s.wheels);
  const [currentId, setCurrentId] = useState<string | null>(null);
  const [draft, setDraft] = useState<Wheel | null>(null);
  const past = useRef<Wheel[]>([]);
  const future = useRef<Wheel[]>([]);
  const savedJson = useRef("");
  const [saveState, setSaveState] = useState<"saved" | "saving" | "dirty">("saved");
  const [selected, setSelected] = useState<string | null>(HUB);
  const [nodes, setNodes] = useState<Node[]>([]);
  const rf = useReactFlow();
  const confirm = useConfirm();

  useEffect(() => {
    startStore({ wheels: true }).then(async () => {
      api.windowReady();
      const pending = await api.takePending();
      const list = useApp.getState().wheels;
      const first = list.find((w) => w.id === pending) ?? list[0];
      if (first) openWheel(first);
    });
    const un = on<string>("editor://open", (id) => {
      const w = useApp.getState().wheels.find((x) => x.id === id);
      if (w) openWheel(w);
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const openWheel = (w: Wheel) => {
    const d = clone(w);
    layoutMissing(d);
    past.current = [];
    future.current = [];
    savedJson.current = JSON.stringify(w);
    setCurrentId(d.id);
    setDraft(d);
    setSelected(HUB);
    setSaveState("saved");
    setTimeout(() => rf.fitView({ padding: 0.25, duration: 400 }), 60);
  };

  // Колесо поменяли снаружи (файлом) и у нас нет несохранённых правок — подхватываем.
  useEffect(() => {
    if (!currentId || !draft) return;
    const ext = wheels.find((w) => w.id === currentId);
    if (!ext) return;
    const extJson = JSON.stringify(ext);
    if (extJson !== savedJson.current && saveState === "saved") {
      const d = clone(ext);
      layoutMissing(d);
      savedJson.current = extJson;
      setDraft(d);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wheels]);

  /** Изменение колеса с записью в историю (Ctrl+Z). */
  const commit = useCallback(
    (fn: (w: Wheel) => void) => {
      setDraft((cur) => {
        if (!cur) return cur;
        const next = clone(cur);
        fn(next);
        past.current.push(cur);
        if (past.current.length > 100) past.current.shift();
        future.current = [];
        return next;
      });
      setSaveState("dirty");
    },
    [],
  );

  const undo = () => {
    const prev = past.current.pop();
    if (!prev || !draft) return;
    future.current.push(draft);
    setDraft(prev);
    setSaveState("dirty");
  };
  const redo = () => {
    const nx = future.current.pop();
    if (!nx || !draft) return;
    past.current.push(draft);
    setDraft(nx);
    setSaveState("dirty");
  };

  // Автосохранение.
  useEffect(() => {
    if (!draft || saveState !== "dirty") return;
    const t = setTimeout(async () => {
      setSaveState("saving");
      try {
        const saved = await api.saveWheel(draft);
        savedJson.current = JSON.stringify(saved ?? draft);
        setSaveState("saved");
      } catch (e) {
        toast(String(e), "err");
        setSaveState("dirty");
      }
    }, 500);
    return () => clearTimeout(t);
  }, [draft, saveState]);

  // Горячие клавиши редактора.
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.ctrlKey && e.code === "KeyZ" && !e.shiftKey) (e.preventDefault(), undo());
      else if (e.ctrlKey && (e.code === "KeyY" || (e.code === "KeyZ" && e.shiftKey))) (e.preventDefault(), redo());
      else if ((e.key === "Delete" || e.key === "Backspace") && selected && selected !== HUB) (e.preventDefault(), deleteNode(selected));
      else if (e.ctrlKey && e.code === "KeyD" && selected && selected !== HUB) (e.preventDefault(), duplicate(selected));
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const probs = useMemo(() => (draft ? problems(draft) : new Map<string, string>()), [draft]);

  // Узлы React Flow строятся из колеса; при перетаскивании живут своей жизнью до отпускания.
  useEffect(() => {
    if (!draft) return setNodes([]);
    setNodes((prev) => {
      const prevMap = new Map(prev.map((n) => [n.id, n]));
      const out: Node[] = [];
      const keep = (n: Node): Node => {
        const p = prevMap.get(n.id);
        return p ? { ...n, measured: p.measured, selected: n.id === selected } : { ...n, selected: n.id === selected };
      };
      out.push(
        keep({
          id: HUB,
          type: "hub",
          position: draft.ui ?? { x: -HUB_SIZE / 2, y: -HUB_SIZE / 2 },
          data: { name: draft.name, hotkey: draft.hotkey, count: draft.items.length, problem: probs.get(HUB), color: draft.color },
          deletable: false,
        }),
      );
      const add = (list: WheelItem[], loose: boolean) =>
        walk(list, (it) => {
          out.push(keep({ id: it.id, type: "item", position: it.ui ?? { x: 0, y: 0 }, data: { item: it, problem: probs.get(it.id), loose } }));
        });
      add(draft.items, false);
      add(draft.loose ?? [], true);
      return out;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft, probs]);

  useEffect(() => {
    setNodes((ns) => ns.map((n) => (n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected]);

  const edges: Edge[] = useMemo(() => {
    if (!draft) return [];
    const out: Edge[] = [];
    const sel = selected;
    draft.items.forEach((it) => out.push({ id: `e-${HUB}-${it.id}`, source: HUB, target: it.id, type: "thread", data: { hot: sel === it.id || sel === HUB } }));
    const sub = (list: WheelItem[]) =>
      walk(list, (it) => {
        (it.children ?? []).forEach((c) => out.push({ id: `e-${it.id}-${c.id}`, source: it.id, target: c.id, type: "thread", data: { hot: sel === c.id || sel === it.id } }));
      });
    sub(draft.items);
    sub(draft.loose ?? []);
    return out;
  }, [draft, selected]);

  const onNodesChange = useCallback((changes: NodeChangeset<Node>) => {
    setNodes((ns) => changes.applyTo(ns));
    for (const c of changes) if (c.type === "select" && c.selected) setSelected(c.id);
  }, []);

  const onNodeDragStop = useCallback(
    (_: unknown, __: Node, dragged: Node[]) => {
      commit((w) => {
        for (const n of dragged) {
          if (n.id === HUB) w.ui = { ...n.position };
          else {
            const f = find(w, n.id);
            if (f) f.item.ui = { ...n.position };
          }
        }
        sortByAngle(w);
      });
    },
    [commit],
  );

  const onConnect = useCallback(
    (c: Connection) => {
      if (!draft || !c.source || !c.target) return;
      if (!canConnect(draft, c.source, c.target)) return toast("Нить можно тянуть только от центра колеса или от подменю", "err");
      commit((w) => {
        const it = detach(w, c.target!);
        if (!it) return;
        if (c.source === HUB) w.items.push(it);
        else {
          const p = find(w, c.source!);
          if (!p) return;
          p.item.children = [...(p.item.children ?? []), it];
        }
        sortByAngle(w);
      });
    },
    [draft, commit],
  );

  const onEdgesDelete = useCallback(
    (es: Edge[]) => {
      commit((w) => {
        for (const e of es) {
          const it = detach(w, e.target);
          if (it) w.loose = [...(w.loose ?? []), it];
        }
      });
    },
    [commit],
  );

  /** Новый узел: цепляется к ближайшему центру или подменю, если рядом. */
  const addNodeAt = (type: ActionType | "none", flowPos: { x: number; y: number }) => {
    if (!draft) return;
    const item = newItem(type, flowPos);
    commit((w) => {
      let best: { id: string; d: number } = { id: HUB, d: Math.hypot(hubCenter(w).x - flowPos.x, hubCenter(w).y - flowPos.y) };
      walk(w.items, (it) => {
        if (it.action.type !== "submenu") return;
        const c = center(it);
        const d = Math.hypot(c.x - flowPos.x, c.y - flowPos.y);
        if (d < best.d) best = { id: it.id, d };
      });
      if (best.d < 340) {
        if (best.id === HUB) w.items.push(item);
        else {
          const p = find(w, best.id)!;
          p.item.children = [...(p.item.children ?? []), item];
        }
        sortByAngle(w);
      } else {
        w.loose = [...(w.loose ?? []), item];
      }
    });
    setSelected(item.id);
  };

  const onDrop = (e: React.DragEvent) => {
    e.preventDefault();
    const type = e.dataTransfer.getData(DND) as ActionType;
    if (type) {
      addNodeAt(type, rf.screenToFlowPosition({ x: e.clientX, y: e.clientY }));
      return;
    }
    // Перетащили файл .wheel — импорт.
    const file = e.dataTransfer.files?.[0];
    if (file && file.name.toLowerCase().endsWith(".wheel")) importText(file.text());
  };

  const importText = async (p: Promise<string>) => {
    try {
      const w = await api.importWheelText(await p);
      toast(`Колесо «${w.name}» импортировано`);
      setTimeout(() => {
        const fresh = useApp.getState().wheels.find((x) => x.id === w.id);
        if (fresh) openWheel(fresh);
      }, 150);
    } catch (e) {
      toast(String(e), "err");
    }
  };

  const deleteNode = async (id: string) => {
    if (!draft) return;
    const f = find(draft, id);
    if (!f) return;
    const kids = f.item.children?.length ?? 0;
    if (kids > 0 && !(await confirm.ask(`Удалить подменю «${f.item.label}» вместе с ${kids} действиями внутри?`))) return;
    commit((w) => void detach(w, id));
    setSelected(HUB);
  };

  const duplicate = (id: string) => {
    commit((w) => {
      const f = find(w, id);
      if (!f) return;
      const copy = clone(f.item);
      const reid = (it: WheelItem) => {
        it.id = uid("i");
        it.children?.forEach(reid);
      };
      reid(copy);
      if (copy.ui) copy.ui = { x: copy.ui.x + 40, y: copy.ui.y + 40 };
      if (f.parent === null) w.items.push(copy);
      else if (f.parent === "loose") w.loose = [...(w.loose ?? []), copy];
      else f.parent.children = [...(f.parent.children ?? []), copy];
      sortByAngle(w);
    });
  };

  const updateItem = (it: WheelItem) =>
    commit((w) => {
      const f = find(w, it.id);
      if (!f) return;
      // Подменю стало обычным действием — его дети не теряются, а становятся свободными узлами.
      if (f.item.children?.length && !it.children) w.loose = [...(w.loose ?? []), ...f.item.children];
      Object.keys(f.item).forEach((k) => delete (f.item as unknown as Record<string, unknown>)[k]);
      Object.assign(f.item, it);
    });

  const newWheel = async () => {
    const w: Wheel = { version: 1, id: uid("w"), name: "Новое колесо", hotkey: "", apps: [], items: [], order: wheels.length };
    const saved = await api.saveWheel(w);
    setTimeout(() => openWheel(saved ?? w), 100);
  };

  const exportWheel = async () => {
    if (!draft || !inTauri) return;
    const p = await saveDialog({ defaultPath: `${draft.name}.wheel`, filters: [{ name: "Колесо", extensions: ["wheel"] }] });
    if (p) {
      await api.exportWheel(draft.id, p).then(() => toast("Колесо сохранено в файл")).catch((e) => toast(String(e), "err"));
    }
  };

  const importDialog = async () => {
    if (!inTauri) return;
    const p = await openDialog({ multiple: false, filters: [{ name: "Колесо", extensions: ["wheel", "json"] }] });
    if (typeof p === "string") {
      // Файл читает ядро.
      try {
        const w = await api.importWheelFile(p);
        toast(`Колесо «${w.name}» импортировано`);
        setTimeout(() => {
          const fresh = useApp.getState().wheels.find((x) => x.id === w.id);
          if (fresh) openWheel(fresh);
        }, 150);
      } catch (e) {
        toast(String(e), "err");
      }
    }
  };

  const deleteWheel = async () => {
    if (!draft) return;
    if (!(await confirm.ask(`Удалить колесо «${draft.name}»? Это нельзя отменить.`))) return;
    await api.deleteWheel(draft.id);
    setDraft(null);
    setCurrentId(null);
    setTimeout(() => {
      const first = useApp.getState().wheels[0];
      if (first) openWheel(first);
    }, 150);
  };

  const sel = draft && selected && selected !== HUB ? find(draft, selected) : null;

  // Подсветка в превью: какой сектор сейчас выбран в паутине.
  const previewState = useMemo(() => {
    if (!draft || !sel) return { hover: { ring: 0, index: -1 }, openSub: null as number | null };
    if (sel.parent === null) {
      return { hover: { ring: 1, index: sel.index }, openSub: sel.item.action.type === "submenu" ? sel.index : null };
    }
    if (sel.parent !== "loose") {
      const pi = draft.items.findIndex((x) => x.id === (sel.parent as WheelItem).id);
      if (pi >= 0) return { hover: { ring: 2, index: sel.index }, openSub: pi };
    }
    return { hover: { ring: 0, index: -1 }, openSub: null };
  }, [draft, sel]);

  return (
    <div className="appwin editor">
      <TitleBar title="Редактор колёс">
        <span className={"save-state " + saveState}>{saveState === "saved" ? "Сохранено" : saveState === "saving" ? "Сохраняю…" : "Есть правки"}</span>
        <button className="btn small ghost icon" title="Отменить (Ctrl+Z)" onClick={undo} disabled={!past.current.length}>
          <L name="Undo2" size={16} />
        </button>
        <button className="btn small ghost icon" title="Повторить (Ctrl+Y)" onClick={redo} disabled={!future.current.length}>
          <L name="Redo2" size={16} />
        </button>
      </TitleBar>
      <div className="editor-body">
        <aside className="wheel-list scroll">
          <div className="label" style={{ margin: "4px 6px 8px" }}>Колёса</div>
          {wheels.map((w) => (
            <button key={w.id} className={"wheel-li" + (w.id === currentId ? " on" : "")} onClick={() => openWheel(w)}>
              <span className="dot" style={{ background: w.color || "var(--accent)" }} />
              <span className="grow ellipsis" style={{ textAlign: "left" }}>{w.name}</span>
              {w.hotkey && <span className="kbd">{w.hotkey}</span>}
            </button>
          ))}
          <button className="btn" style={{ width: "100%", marginTop: 8 }} onClick={newWheel}>
            <L name="Plus" size={15} /> Новое колесо
          </button>
          <button className="btn ghost" style={{ width: "100%", marginTop: 4 }} onClick={importDialog}>
            <L name="Import" size={15} /> Импорт .wheel
          </button>
          <div className="dim" style={{ fontSize: 11.5, margin: "10px 6px", lineHeight: 1.4 }}>
            Файл .wheel можно просто перетащить на окно.
          </div>
        </aside>

        <div className="canvas" onDragOver={(e) => (e.preventDefault(), (e.dataTransfer.dropEffect = "copy"))} onDrop={onDrop}
          onDoubleClick={(e) => {
            if ((e.target as HTMLElement).classList.contains("react-flow__pane")) addNodeAt("none", rf.screenToFlowPosition({ x: e.clientX, y: e.clientY }));
          }}>
          {draft ? (
            <ReactFlow
              nodes={nodes}
              edges={edges}
              nodeTypes={nodeTypes}
              edgeTypes={edgeTypes}
              onNodesChange={onNodesChange}
              onNodeDragStop={onNodeDragStop}
              onConnect={onConnect}
              onEdgesDelete={onEdgesDelete}
              isValidConnection={(c) => !!draft && !!c.source && !!c.target && canConnect(draft, c.source, c.target)}
              onPaneClick={() => setSelected(HUB)}
              connectionMode={ConnectionMode.Loose}
              connectionRadius={70}
              zoomOnDoubleClick={false}
              deleteKeyCode={null}
              minZoom={0.3}
              maxZoom={2}
              proOptions={{ hideAttribution: true }}
              fitView
            >
              <Background variant={BackgroundVariant.Dots} gap={22} size={1.2} />
              <Controls showInteractive={false} position="bottom-left" />
            </ReactFlow>
          ) : (
            <div className="empty" style={{ paddingTop: 120 }}>Выбери колесо слева или создай новое</div>
          )}
          {draft && (
            <div className="palette glass">
              <div className="label" style={{ margin: "2px 4px 6px" }}>Перетащи на полотно</div>
              {ACTION_TYPES.map((t) => (
                <div
                  key={t.type}
                  className="pal-item"
                  draggable
                  onDragStart={(e) => {
                    e.dataTransfer.setData(DND, t.type);
                    e.dataTransfer.effectAllowed = "copy";
                  }}
                  onDoubleClick={() => {
                    const c = hubCenter(draft);
                    addNodeAt(t.type, { x: c.x + 260, y: c.y + (Math.random() - 0.5) * 200 });
                  }}
                >
                  <L name={t.icon} size={16} />
                  {t.label}
                </div>
              ))}
            </div>
          )}
          {draft && (
            <motion.div className="preview glass" initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }}>
              <div className="label" style={{ position: "absolute", top: 10, left: 12 }}>Превью</div>
              <div className="preview-inner">
                <RadialWheel items={draft.items} cx={300} cy={300} name={draft.name} hover={previewState.hover} openSub={previewState.openSub} preview />
              </div>
            </motion.div>
          )}
        </div>

        <aside className="inspector scroll">
          <AnimatePresence mode="wait">
            {draft && sel ? (
              <motion.div key={sel.item.id} initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }} className="col" style={{ minHeight: "100%" }}>
                <div className="insp-title">Действие</div>
                <ItemInspector item={sel.item} problem={probs.get(sel.item.id)} onChange={updateItem} onDelete={() => deleteNode(sel.item.id)} />
              </motion.div>
            ) : draft ? (
              <motion.div key="hub" initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }} className="col" style={{ gap: 14 }}>
                <div className="insp-title">Колесо</div>
                <div className="field">
                  <label>Название</label>
                  <input className="input" value={draft.name} onChange={(e) => commit((w) => void (w.name = e.target.value))} />
                </div>
                <div className="field">
                  <label>Хоткей (держи — выбирай мышью — отпусти)</label>
                  <HotkeyInput value={draft.hotkey} onChange={(v) => commit((w) => void (w.hotkey = v))} />
                </div>
                <div className="field">
                  <label>Цвет</label>
                  <ColorRow value={draft.color} onChange={(c) => commit((w) => void (w.color = c))} />
                </div>
                <AppsBinding apps={draft.apps} onChange={(apps) => commit((w) => void (w.apps = apps))} />
                {probs.get(HUB) && <div className="hint warn"><L name="TriangleAlert" size={14} /> {probs.get(HUB)}</div>}
                <div className="hint">
                  <L name="Info" size={14} /> Перетащи действие из палитры к центру колеса — оно сразу станет сектором. Порядок секторов по кругу = расположение узлов вокруг центра. Двойной клик по полотну — новый узел. Ctrl+D — копия узла.
                </div>
                <div className="row" style={{ flexWrap: "wrap" }}>
                  <button className="btn" onClick={exportWheel}><L name="Share2" size={15} /> Экспорт .wheel</button>
                  <button className="btn danger" onClick={deleteWheel}><L name="Trash2" size={15} /> Удалить</button>
                </div>
              </motion.div>
            ) : null}
          </AnimatePresence>
        </aside>
      </div>
      {confirm.node}
    </div>
  );
}

function AppsBinding({ apps, onChange }: { apps: string[]; onChange: (a: string[]) => void }) {
  const [v, setV] = useState("");
  const add = () => {
    const name = v.trim().toLowerCase().split(/[\\/]/).pop() ?? "";
    if (name && !apps.includes(name)) onChange([...apps, name.endsWith(".exe") ? name : name + ".exe"]);
    setV("");
  };
  return (
    <div className="field">
      <label>Только в программах (пусто — везде)</label>
      <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
        {apps.map((a) => (
          <span key={a} className="chip">
            {a}
            <button className="btn small icon ghost" style={{ width: 18, height: 18 }} onClick={() => onChange(apps.filter((x) => x !== a))}>
              <L name="X" size={12} />
            </button>
          </span>
        ))}
      </div>
      <div className="row" style={{ gap: 6 }}>
        <input className="input" placeholder="code.exe" value={v} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add()} />
        <button className="btn small" onClick={add}>Добавить</button>
      </div>
      <span className="dim" style={{ fontSize: 11.5 }}>
        Колесо с тем же хоткеем, но привязанное к программе, откроется вместо общего, когда эта программа активна.
      </span>
    </div>
  );
}

