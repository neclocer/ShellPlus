import { MotionConfig } from "framer-motion";
import { lazy, StrictMode, Suspense, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { Toasts } from "./components/ui";
import { installErrorLogging, windowLabel } from "./lib/ipc";
import { useApp } from "./lib/store";
import { reducedMotion, useThemeSync } from "./lib/theme";
import "./styles.css";
import "./components/ui.css";

const Island = lazy(() => import("./windows/island/Island"));
const WheelWindow = lazy(() => import("./windows/WheelWindow"));
const Lyrics = lazy(() => import("./windows/Lyrics"));
const Settings = lazy(() => import("./windows/settings/Settings"));
const Editor = lazy(() => import("./windows/editor/Editor"));
const Placeholder = lazy(() => import("./windows/Placeholder"));
const Terminal = lazy(() => import("./windows/Terminal"));
const Files = lazy(() => import("./windows/Files"));
const Dock = lazy(() => import("./windows/Dock"));
const Widgets = lazy(() => import("./windows/Widgets"));
const Shot = lazy(() => import("./windows/Shot"));
const Clipboard = lazy(() => import("./windows/Clipboard"));
const Wallpaper = lazy(() => import("./windows/Wallpaper"));
const Mascot = lazy(() => import("./windows/Mascot"));
const Explorer = lazy(() => import("./windows/Explorer"));
const Launcher = lazy(() => import("./windows/Launcher"));
const FileWheel = lazy(() => import("./windows/FileWheel"));
const GhostWindow = lazy(() => import("./windows/Ghost"));

function screenFor(label: string) {
  switch (label) {
    case "island":
      return <Island />;
    case "wheel":
      return <WheelWindow />;
    case "lyrics":
      return <Lyrics />;
    case "settings":
      return <Settings />;
    case "editor":
      return <Editor />;
    case "terminal":
      return <Terminal />;
    case "files":
      return <Files />;
    case "dock":
      return <Dock />;
    case "widgets":
      return <Widgets />;
    case "shot":
      return <Shot />;
    case "clipboard":
      return <Clipboard />;
    case "wallpaper":
      return <Wallpaper />;
    case "mascot":
      return <Mascot />;
    case "explorer":
      return <Explorer />;
    case "launcher":
      return <Launcher />;
    case "filewheel":
      return <FileWheel />;
    case "ghost":
      return <GhostWindow />;
    default:
      return <Placeholder label={label} />;
  }
}

function Root() {
  const label = windowLabel();
  useThemeSync();
  const general = useApp((s) => s.config?.general);
  useEffect(() => {
    document.body.dataset.window = label;
  }, [label]);
  const game = useApp((s) => s.fullscreen.busy);
  useEffect(() => {
    document.body.classList.toggle("game-mode", game);
  }, [game]);
  const rm = reducedMotion(general) || game;
  const appWindow = !["island", "wheel", "lyrics", "dock", "widgets", "wallpaper", "mascot", "clipboard", "shot", "launcher", "filewheel"].includes(label);
  return (
    <MotionConfig reducedMotion={rm ? "always" : "never"}>
      <Suspense fallback={null}>{screenFor(label)}</Suspense>
      {appWindow && <Toasts />}
    </MotionConfig>
  );
}

installErrorLogging();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);

