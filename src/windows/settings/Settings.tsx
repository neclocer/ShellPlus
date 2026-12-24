// Окно настроек: всё настраивается здесь, без ручной правки файлов.
import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { TitleBar } from "../../components/ui";
import { api, on } from "../../lib/ipc";
import { startStore, useApp } from "../../lib/store";
import "./settings.css";
import { SECTIONS } from "./registry";

export default function Settings() {
  const config = useApp((s) => s.config);
  const [section, setSection] = useState("appearance");
  useEffect(() => {
    startStore({ wheels: true, weather: true, media: true }).then(async () => {
      const p = await api.takePending();
      if (p && SECTIONS.some((s) => s.id === p)) setSection(p);
      api.windowReady();
    });
    const un = on<string>("settings://section", (s) => SECTIONS.some((x) => x.id === s) && setSection(s));
    return () => {
      un.then((f) => f());
    };
  }, []);
  const cur = SECTIONS.find((s) => s.id === section) ?? SECTIONS[0];
  return (
    <div className="appwin settings">
      <TitleBar title="ShellPlus" />
      <div className="settings-body">
        <nav className="settings-nav scroll">
          {SECTIONS.filter((s) => !s.hidden).map((s) =>
            s.group ? (
              <div key={s.id} className="nav-group">{s.title}</div>
            ) : (
              <button key={s.id} className={"nav-item" + (s.id === cur.id ? " on" : "")} onClick={() => setSection(s.id)}>
                {s.id === cur.id && <motion.span layoutId="navpill" className="nav-pill" transition={{ type: "spring", stiffness: 500, damping: 36 }} />}
                <span className="nav-label">
                  <L name={s.icon} size={17} />
                  {s.title}
                </span>
                {s.soon && <span className="badge" style={{ marginLeft: "auto", position: "relative" }}>скоро</span>}
              </button>
            ),
          )}
        </nav>
        <main className="settings-main scroll">
          <AnimatePresence mode="wait">
            <motion.div key={cur.id} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -4 }} transition={{ duration: 0.16 }} className="settings-page">
              {config ? cur.render() : null}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>
    </div>
  );
}
