import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { Seg, SettingRow, Toggle, toast } from "../../components/ui";
import { api, inTauri, invoke, on } from "../../lib/ipc";
import type { TgStatus } from "../../lib/types";
import { Head, useSection } from "./sections";

const STATE_TEXT: Record<string, string> = {
  off: "Выключен",
  no_lib: "Нет библиотеки tdjson.dll",
  no_keys: "Нет ключей",
  starting: "Подключаюсь",
  wait_phone: "Нужен номер телефона",
  wait_code: "Нужен код",
  wait_password: "Нужен пароль двухэтапной проверки",
  wait_email: "Нужна почта",
  wait_email_code: "Нужен код из почты",
  wait_registration: "Номер не зарегистрирован",
  wait_other_device: "Подтверди на другом устройстве",
  ready: "Вход выполнен",
  closing: "Отключаюсь",
};

export function TelegramSettings() {
  const [t, patch] = useSection("telegram");
  const [st, setSt] = useState<TgStatus | null>(inTauri ? null : { state: "off", hint: "", me: "", error: "", has_keys: false, lib: "" });
  const [apiId, setApiId] = useState("");
  const [apiHash, setApiHash] = useState("");
  const [field, setField] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
    invoke<TgStatus>("telegram_status").then(setSt).catch(() => {});
    const u = on<TgStatus>("tg://status", (s) => (setSt(s), setBusy(false)));
    return () => void u.then((f) => f());
  }, []);
  useEffect(() => setField(""), [st?.state]);

  const call = (cmd: string, args?: Record<string, unknown>, after?: () => void) => {
    if (!inTauri) return;
    setBusy(true);
    invoke(cmd, args)
      .then(() => after?.())
      .catch((e) => toast(String(e), "err"))
      .finally(() => setTimeout(() => setBusy(false), 600));
  };

  const saveKeys = () =>
    call("telegram_save_keys", { apiId: Number(apiId.trim()), apiHash: apiHash.trim() }, () => {
      setApiId("");
      setApiHash("");
      toast("Ключи сохранены в диспетчере учётных данных Windows");
      invoke<TgStatus>("telegram_status").then(setSt);
    });

  const pickLib = async () => {
    const p = await openDialog({ filters: [{ name: "tdjson.dll", extensions: ["dll"] }] });
    if (typeof p === "string") patch({ lib_path: p });
  };

  const state = st?.state ?? "off";
  const login: Record<string, { label: string; cmd: string; arg: string; type: string; placeholder: string }> = {
    wait_phone: { label: "Номер телефона", cmd: "telegram_phone", arg: "phone", type: "tel", placeholder: "+79991234567" },
    wait_code: { label: "Код", cmd: "telegram_code", arg: "code", type: "text", placeholder: "12345" },
    wait_email_code: { label: "Код из почты", cmd: "telegram_code", arg: "code", type: "text", placeholder: "12345" },
    wait_password: { label: "Пароль", cmd: "telegram_password", arg: "password", type: "password", placeholder: "пароль двухэтапной проверки" },
    wait_email: { label: "Почта", cmd: "telegram_email", arg: "email", type: "email", placeholder: "you@example.com" },
  };
  const step = login[state];

  return (
    <div>
      <Head
        title="Telegram"
        sub="Новые сообщения из Telegram на острове и быстрый ответ прямо оттуда. Работает через официальную библиотеку TDLib и твой собственный ключ приложения, ShellPlus входит как ещё одно устройство в твоём аккаунте."
      />

      <div className="group-title">1. Библиотека TDLib</div>
      <SettingRow title={st?.lib ? "tdjson.dll найдена" : "tdjson.dll не найдена"} desc={st?.lib || "Положи tdjson.dll рядом с shellplus.exe или укажи путь к ней."}>
        <button className="btn" onClick={pickLib}><L name="FolderOpen" size={15} /> Указать файл</button>
      </SettingRow>
      {t.lib_path && (
        <SettingRow title="Свой путь" desc={t.lib_path}>
          <button className="btn" onClick={() => patch({ lib_path: "" })}>Сбросить</button>
        </SettingRow>
      )}

      <div className="group-title">2. Ключ приложения</div>
      <div className="dim" style={{ fontSize: 12.5, margin: "0 4px 8px", lineHeight: 1.55 }}>
        Открой my.telegram.org, войди по номеру телефона, выбери «API development tools» и создай приложение (название и короткое имя любые, платформа Desktop). Скопируй оттуда api_id и api_hash. Никому их не показывай: они хранятся только в диспетчере учётных данных Windows на этом компьютере.
      </div>
      <SettingRow title={st?.has_keys ? "Ключи сохранены" : "Ключей нет"}>
        <div className="row" style={{ gap: 8 }}>
          <button className="btn" onClick={() => api.runAction({ type: "url", url: "https://my.telegram.org/apps" })}><L name="Globe" size={15} /> my.telegram.org</button>
          {st?.has_keys && <button className="btn" disabled={busy} onClick={() => call("telegram_forget_keys", undefined, () => invoke<TgStatus>("telegram_status").then(setSt))}>Удалить ключи</button>}
        </div>
      </SettingRow>
      {!st?.has_keys && (
        <div className="row" style={{ gap: 8, margin: "4px 0 10px" }}>
          <input className="input mono" style={{ width: 140 }} placeholder="api_id" inputMode="numeric" value={apiId} onChange={(e) => setApiId(e.target.value.replace(/\D/g, ""))} />
          <input className="input mono grow" type="password" placeholder="api_hash" autoComplete="off" value={apiHash} onChange={(e) => setApiHash(e.target.value)} />
          <button className="btn primary" disabled={busy || !apiId || apiHash.trim().length < 32} onClick={saveKeys}>Сохранить</button>
        </div>
      )}

      <div className="group-title">3. Вход</div>
      <SettingRow title={STATE_TEXT[state] ?? state} desc={state === "ready" && st?.me ? `Аккаунт: ${st.me}` : st?.hint || undefined}>
        <div className="row" style={{ gap: 8 }}>
          {(state === "off" || state === "no_lib" || state === "no_keys") && (
            <button className="btn primary" disabled={busy || !st?.has_keys || !st?.lib} onClick={() => call("telegram_start", undefined, () => patch({ enabled: true }))}>
              <L name="Power" size={15} /> Подключить
            </button>
          )}
          {state === "ready" && <button className="btn" disabled={busy} onClick={() => call("telegram_stop", undefined, () => patch({ enabled: false }))}>Отключить</button>}
          {state === "ready" && <button className="btn" disabled={busy} onClick={() => call("telegram_logout")}>Выйти из аккаунта</button>}
          {state === "wait_code" && <button className="btn" disabled={busy} onClick={() => call("telegram_resend")}>Прислать код ещё раз</button>}
          {!["off", "no_lib", "no_keys", "ready", "closing"].includes(state) && (
            <button className="btn" disabled={busy} onClick={() => call("telegram_stop")}>Отмена</button>
          )}
        </div>
      </SettingRow>
      {step && (
        <form
          className="row"
          style={{ gap: 8, margin: "4px 0 10px" }}
          onSubmit={(e) => {
            e.preventDefault();
            if (field.trim()) call(step.cmd, { [step.arg]: field });
          }}
        >
          <input className="input grow" type={step.type} autoComplete="off" placeholder={step.placeholder} value={field} onChange={(e) => setField(e.target.value)} autoFocus />
          <button className="btn primary" type="submit" disabled={busy || !field.trim()}>Далее</button>
        </form>
      )}
      {st?.error && <div style={{ color: "var(--danger, #ff6b6b)", fontSize: 12.5, margin: "0 4px 10px" }}>{st.error}</div>}
      {step && (
        <div className="dim" style={{ fontSize: 12, margin: "0 4px 10px" }}>
          Код и пароль уходят только в Telegram, ShellPlus их не сохраняет.
        </div>
      )}

      <div className="group-title">Что показывать</div>
      <SettingRow title="Подключаться при запуске ShellPlus">
        <Toggle on={!!t.enabled} onChange={(v) => patch({ enabled: v })} />
      </SettingRow>
      <SettingRow title="Чаты">
        <Seg value={t.chats || "private_groups"} onChange={(v) => patch({ chats: v })} options={[{ id: "private", label: "Личные" }, { id: "private_groups", label: "Личные и группы" }, { id: "all", label: "Всё, и каналы" }]} />
      </SettingRow>
      <SettingRow title="Учитывать «без звука»" desc="Чаты, которые в Telegram без уведомлений, не всплывают на острове, но видны во вкладке.">
        <Toggle on={t.respect_mute !== false} onChange={(v) => patch({ respect_mute: v })} />
      </SettingRow>
      <SettingRow title="Показывать текст" desc="Если выключить, карточка скажет только от кого сообщение.">
        <Toggle on={t.show_text !== false} onChange={(v) => patch({ show_text: v })} />
      </SettingRow>
      <SettingRow title="Молчать, когда открыт Telegram" desc="Если окно Telegram сейчас активно, карточка не всплывает.">
        <Toggle on={t.skip_when_focused !== false} onChange={(v) => patch({ skip_when_focused: v })} />
      </SettingRow>
      <SettingRow title="Отмечать прочитанным после ответа">
        <Toggle on={t.read_on_reply !== false} onChange={(v) => patch({ read_on_reply: v })} />
      </SettingRow>
    </div>
  );
}
