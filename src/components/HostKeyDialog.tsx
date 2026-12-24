import { AnimatePresence, motion } from "framer-motion";
import { useHostKey } from "../lib/servers";
import { L } from "./Icon";

/** Диалог первого подключения: показать отпечаток ключа сервера и спросить, доверять ли. */
export function HostKeyDialog() {
  const ask = useHostKey((s) => s.ask);
  return (
    <AnimatePresence>
      {ask && (
        <motion.div className="confirm-veil" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
          <motion.div className="confirm glass" style={{ maxWidth: 520 }} initial={{ scale: 0.92 }} animate={{ scale: 1 }} exit={{ scale: 0.95 }}>
            {ask.kind === "unknown" ? (
              <>
                <div className="row" style={{ fontWeight: 650, fontSize: 16 }}>
                  <L name="ShieldCheck" size={20} /> Первое подключение к «{ask.server}»
                </div>
                <p className="dim" style={{ lineHeight: 1.5 }}>
                  Сверь отпечаток ключа сервера с тем, что показывает сам сервер
                  (<span className="mono">ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub</span>). Дальше он будет проверяться при каждом подключении.
                </p>
              </>
            ) : (
              <>
                <div className="row" style={{ fontWeight: 650, fontSize: 16, color: "var(--err)" }}>
                  <L name="TriangleAlert" size={20} /> Ключ сервера «{ask.server}» изменился
                </div>
                <p style={{ lineHeight: 1.5 }}>
                  Так бывает после переустановки сервера, но может быть и подменой. Доверяй новому ключу, только если точно знаешь, почему он сменился.
                </p>
                <div className="dim" style={{ fontSize: 12 }}>Был:</div>
                <div className="mono fp">{ask.old}</div>
                <div className="dim" style={{ fontSize: 12, marginTop: 6 }}>Стал:</div>
              </>
            )}
            <div className="mono fp">{ask.fingerprint}</div>
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 14 }}>
              <button className="btn" onClick={() => ask.resolve(false)}>Отмена</button>
              <button className={"btn " + (ask.kind === "changed" ? "danger" : "primary")} onClick={() => ask.resolve(true)}>
                {ask.kind === "changed" ? "Доверять новому ключу" : "Доверять и подключиться"}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
