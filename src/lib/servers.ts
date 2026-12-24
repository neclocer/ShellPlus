// Серверы: вызовы ядра и общий диалог проверки ключа сервера.
import { create } from "zustand";
import { invoke } from "./ipc";

export interface FileEntry {
  name: string;
  is_dir: boolean;
  size: number;
  mtime: number;
  perms: string;
  owner: string;
}

export interface Listing {
  path: string;
  parent?: string | null;
  entries: FileEntry[];
  drives?: string[];
}

export const srv = {
  setSecret: (id: string, user: string, secret: string) => invoke<void>("server_set_secret", { id, user, secret }),
  hasSecret: (id: string) => invoke<boolean>("server_has_secret", { id }),
  deleteSecret: (id: string) => invoke<void>("server_delete_secret", { id }),
  test: (id: string) => invoke<string>("server_test", { id }),
  trust: (id: string, fingerprint: string) => invoke<void>("server_trust", { id, fingerprint }),
  exec: (id: string, command: string) => invoke<{ code: number; out: string }>("ssh_exec", { id, command }),
  termOpen: (server: string, cols: number, rows: number, command?: string) => invoke<string>("term_open", { server, cols, rows, command }),
  termWrite: (id: string, data: string) => invoke<void>("term_write", { id, data }),
  termResize: (id: string, cols: number, rows: number) => invoke<void>("term_resize", { id, cols, rows }),
  termClose: (id: string) => invoke<void>("term_close", { id }),
  list: (server: string, path: string) => invoke<Listing>("sftp_list", { server, path }),
  op: (server: string, op: "mkdir" | "rm" | "rmdir" | "rmrf" | "rename" | "chmod", a: string, b?: string) => invoke<void>("sftp_op", { server, op, a, b }),
  download: (server: string, remote: string, localDir: string, id: string) => invoke<string>("sftp_download", { server, remote, localDir, id }),
  upload: (server: string, local: string, remoteDir: string, id: string) => invoke<string>("sftp_upload", { server, local, remoteDir, id }),
  edit: (server: string, remote: string) => invoke<string>("sftp_edit", { server, remote }),
  localList: (path: string) => invoke<Listing>("local_list", { path }),
  localOp: (op: "mkdir" | "rm" | "rename" | "open", a: string, b?: string) => invoke<void>("local_op", { op, a, b }),
  status: (id: string) => invoke<{ id: string; online: boolean; latency_ms: number; disk: { size: string; used: string; free: string; percent: string } | null }>("server_status", { id }),
  reset: () => invoke<void>("servers_reset"),
};

// ---------- Проверка ключа сервера ----------

interface HostKeyAsk {
  server: string;
  kind: "unknown" | "changed";
  fingerprint: string;
  old?: string;
  resolve: (ok: boolean) => void;
}

export const useHostKey = create<{ ask: HostKeyAsk | null }>(() => ({ ask: null }));

/**
 * Выполняет операцию с сервером. Если сервер новый — показывает отпечаток ключа и после
 * подтверждения повторяет операцию. Если ключ сменился — предупреждает.
 */
export async function withHostKey<T>(serverId: string, serverName: string, fn: () => Promise<T>): Promise<T> {
  try {
    return await fn();
  } catch (e) {
    const msg = String(e);
    if (msg.startsWith("hostkey-unknown|") || msg.startsWith("hostkey-changed|")) {
      const parts = msg.split("|");
      const kind = parts[0] === "hostkey-unknown" ? "unknown" : "changed";
      const fingerprint = kind === "unknown" ? parts[1] : parts[2];
      const ok = await new Promise<boolean>((resolve) =>
        useHostKey.setState({ ask: { server: serverName, kind, fingerprint, old: kind === "changed" ? parts[1] : undefined, resolve } }),
      );
      useHostKey.setState({ ask: null });
      if (!ok) throw new Error("Подключение отменено");
      await srv.trust(serverId, fingerprint);
      return await fn();
    }
    throw e;
  }
}

export function fmtSize(n: number): string {
  if (n < 1024) return `${n} Б`;
  const u = ["КБ", "МБ", "ГБ", "ТБ"];
  let v = n / 1024, i = 0;
  while (v >= 1024 && i < u.length - 1) (v /= 1024), i++;
  return `${v.toFixed(v < 10 ? 1 : 0)} ${u[i]}`;
}

export function fmtDate(unix: number): string {
  if (!unix) return "";
  return new Date(unix * 1000).toLocaleString("ru-RU", { day: "2-digit", month: "2-digit", year: "2-digit", hour: "2-digit", minute: "2-digit" });
}
