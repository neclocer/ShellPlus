import { useEffect } from "react";
import { TitleBar } from "../components/ui";
import { api } from "../lib/ipc";
import { startStore } from "../lib/store";

export default function Placeholder({ label }: { label: string }) {
  useEffect(() => {
    startStore().then(() => api.windowReady());
  }, []);
  return (
    <div className="appwin">
      <TitleBar title="ShellPlus" />
      <div className="empty">Окно «{label}» появится на следующих этапах.</div>
    </div>
  );
}
