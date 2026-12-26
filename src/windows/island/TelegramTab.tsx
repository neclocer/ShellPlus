import { useEffect, useMemo, useRef, useState } from "react";
import { L } from "../../components/Icon";
import { api, inTauri, invoke, on } from "../../lib/ipc";
import type { TgMsg, TgStatus } from "../../lib/types";

let wanted: number | null = null;
/** Какой чат открыть, когда вкладка появится (клик по карточке острова). */
export function openTgChat(chat: number) {
  wanted = chat;
  window.dispatchEvent(new CustomEvent("tg-open", { detail: chat }));
}

const demo: TgMsg[] = [
  { chat_id: 1, id: 1, chat: "Маша", sender: "Маша", text: "Привет! Во сколько завтра занятие?", at: Date.now() - 600_000, out: false, private: true },
  { chat_id: 1, id: 2, chat: "Маша", sender: "Ты", text: "В 17:00, как обычно", at: Date.now() - 500_000, out: true, private: true },
  { chat_id: 2, id: 3, chat: "Группа ИСП9-24АП", sender: "Староста", text: "Завтра пара в 301", at: Date.now() - 120_000, out: false, private: false },
];

const time = (t: number) => new Date(t).toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });

export function TelegramTab() {
  const [status, setStatus] = useState<TgStatus | null>(inTauri ? null : { state: "ready", hint: "", me: "Никита", error: "", has_keys: true, lib: "tdjson.dll" });
  const [msgs, setMsgs] = useState<TgMsg[]>(inTauri ? [] : demo);
  const [chat, setChat] = useState<number | null>(wanted);
  const [text, setText] = useState("");
  const [err, setErr] = useState("");
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const open = (e: Event) => setChat((e as CustomEvent<number>).detail);
    window.addEventListener("tg-open", open);
    if (!inTauri) return () => window.removeEventListener("tg-open", open);
    invoke<TgStatus>("telegram_status").then(setStatus).catch(() => {});
    invoke<TgMsg[]>("telegram_recent").then(setMsgs).catch(() => {});
    const a = on<TgStatus>("tg://status", setStatus);
    const b = on<TgMsg>("tg://message", (m) => setMsgs((l) => [...l.filter((x) => !(x.chat_id === m.chat_id && x.id === m.id)), m].slice(-300)));
    return () => {
      window.removeEventListener("tg-open", open);
      a.then((f) => f());
      b.then((f) => f());
    };
  }, []);

  const chats = useMemo(() => {
    const m = new Map<number, { id: number; title: string; last: TgMsg; unread: number }>();
    for (const x of msgs) {
      const c = m.get(x.chat_id) ?? { id: x.chat_id, title: x.chat, last: x, unread: 0 };
      c.last = x;
      if (x.chat) c.title = x.chat;
      c.unread = x.out ? 0 : c.unread + 1;
      m.set(x.chat_id, c);
    }
    return [...m.values()].sort((a, b) => b.last.at - a.last.at);
  }, [msgs]);

  const current = chat ?? chats[0]?.id ?? null;
  const thread = msgs.filter((x) => x.chat_id === current).slice(-40);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [thread.length, current]);

  if (status && status.state !== "ready") {
    const why: Record<string, string> = {
      off: status.has_keys ? "Telegram выключен" : "Telegram ещё не настроен",
      no_lib: "Не найдена библиотека tdjson.dll",
      no_keys: "Нужны ключи api_id и api_hash",
      starting: "Подключаюсь…",
      closing: "Отключаюсь…",
    };
    return (
      <div className="empty" style={{ paddingTop: 40 }}>
        <L name="Send" size={26} />
        <div>{why[status.state] ?? "Нужно войти в аккаунт"}</div>
        <button className="btn small" onClick={() => api.openWindow("settings", "telegram")}>Открыть настройки Telegram</button>
      </div>
    );
  }

  const send = () => {
    const t = text.trim();
    if (!t || current == null) return;
    setText("");
    setErr("");
    if (!inTauri) {
      setMsgs((l) => [...l, { chat_id: current, id: Date.now(), chat: thread[0]?.chat ?? "", sender: "Ты", text: t, at: Date.now(), out: true, private: true }]);
      return;
    }
    invoke("telegram_send", { chatId: current, text: t }).catch((e) => (setErr(String(e)), setText(t)));
  };

  return (
    <div className="tg">
      <div className="tg-chats scroll">
        {chats.length === 0 && <div className="dim" style={{ fontSize: 12, padding: 8 }}>Новые сообщения появятся здесь</div>}
        {chats.map((c) => (
          <button key={c.id} className={"tg-chat" + (c.id === current ? " on" : "")} onClick={() => setChat(c.id)}>
            <span className="tg-ava">{c.title.slice(0, 1).toUpperCase()}</span>
            <span className="grow" style={{ minWidth: 0 }}>
              <span className="ellipsis tg-title">{c.title}</span>
              <span className="ellipsis dim tg-last">{c.last.out ? "Ты: " : ""}{c.last.text}</span>
            </span>
            {c.unread > 0 && <b className="tg-badge num">{c.unread}</b>}
          </button>
        ))}
      </div>
      <div className="tg-thread">
        <div className="tg-msgs scroll" ref={listRef}>
          {thread.map((m) => (
            <div key={m.id} className={"tg-msg" + (m.out ? " out" : "")}>
              {!m.out && !m.private && m.sender && <div className="tg-from">{m.sender}</div>}
              <div className="tg-text">{m.text}</div>
              <div className="tg-time dim num">{time(m.at)}</div>
            </div>
          ))}
        </div>
        {err && <div className="tg-err">{err}</div>}
        {current != null && (
          <div className="tg-input">
            <input
              className="input grow"
              placeholder="Ответить…"
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && !e.shiftKey && (e.preventDefault(), send())}
            />
            <button className="btn small icon" title="Прочитано" onClick={() => inTauri && invoke("telegram_read", { chatId: current })}>
              <L name="CheckCheck" size={15} />
            </button>
            <button className="btn small primary icon" title="Отправить" disabled={!text.trim()} onClick={send}>
              <L name="Send" size={15} />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
