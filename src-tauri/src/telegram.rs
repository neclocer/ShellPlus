//! Telegram через официальную библиотеку TDLib (tdjson.dll).
//!
//! Библиотека загружается во время работы: рядом с exe или по пути из настроек.
//! Ключи api_id и api_hash пользователь получает сам на my.telegram.org и вводит в настройках,
//! они хранятся в диспетчере учётных данных Windows. Номер, код и пароль двухэтапной проверки
//! передаются в TDLib и нигде не сохраняются ShellPlus. Сессию хранит TDLib в папке данных,
//! её база зашифрована случайным ключом, который тоже лежит в диспетчере учётных данных.

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

const KEYS_TARGET: &str = "ShellPlus:telegram:keys";
const DBKEY_TARGET: &str = "ShellPlus:telegram:dbkey";
const MAX_RECENT: usize = 300;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// off, no_lib, no_keys, starting, wait_phone, wait_code, wait_password, wait_email, wait_email_code,
    /// wait_registration, wait_other_device, ready, closing, error
    pub state: String,
    pub hint: String,
    pub me: String,
    pub error: String,
    pub has_keys: bool,
    pub lib: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Msg {
    pub chat_id: i64,
    pub id: i64,
    pub chat: String,
    pub sender: String,
    pub text: String,
    pub at: i64,
    pub out: bool,
    pub private: bool,
}

#[derive(Clone, Debug, Default)]
struct Chat {
    title: String,
    /// private, group, channel
    kind: String,
    use_default_mute: bool,
    mute_for: i64,
}

#[derive(Default)]
pub struct Model {
    chats: HashMap<i64, Chat>,
    users: HashMap<i64, String>,
    scope_mute: HashMap<String, i64>,
    pub status: Status,
    pub recent: Vec<Msg>,
    started_at: i64,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Send(Value),
    Status,
    New(Msg, bool),
    Closed,
}

pub struct Params {
    pub api_id: i64,
    pub api_hash: String,
    pub db_key: String,
    pub dir: PathBuf,
    pub version: String,
}

pub fn tdlib_parameters(p: &Params) -> Value {
    json!({
        "@type": "setTdlibParameters",
        "@extra": "auth",
        "use_test_dc": false,
        "database_directory": p.dir.join("db").display().to_string(),
        "files_directory": p.dir.join("files").display().to_string(),
        "database_encryption_key": p.db_key,
        "use_file_database": false,
        "use_chat_info_database": true,
        "use_message_database": true,
        "use_secret_chats": false,
        "api_id": p.api_id,
        "api_hash": p.api_hash,
        "system_language_code": "ru",
        "device_model": "ShellPlus",
        "system_version": "Windows",
        "application_version": p.version,
    })
}

fn num(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

fn chat_kind(t: &Value) -> String {
    match t["@type"].as_str().unwrap_or("") {
        "chatTypePrivate" | "chatTypeSecret" => "private".into(),
        "chatTypeSupergroup" if t["is_channel"].as_bool().unwrap_or(false) => "channel".into(),
        _ => "group".into(),
    }
}

fn ftext(v: &Value) -> String {
    v["text"].as_str().map(str::to_string).or_else(|| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// Короткий текст сообщения для карточки.
pub fn content_text(c: &Value) -> String {
    let caption = |label: &str| {
        let cap = ftext(&c["caption"]);
        if cap.is_empty() { label.to_string() } else { format!("{label} {cap}") }
    };
    match c["@type"].as_str().unwrap_or("") {
        "messageText" => ftext(&c["text"]),
        "messagePhoto" => caption("[Фото]"),
        "messageVideo" => caption("[Видео]"),
        "messageAnimation" => caption("[GIF]"),
        "messageDocument" => {
            let name = c["document"]["file_name"].as_str().unwrap_or("");
            caption(&if name.is_empty() { "[Файл]".to_string() } else { format!("[Файл {name}]") })
        }
        "messageAudio" => caption("[Аудио]"),
        "messageVoiceNote" => caption("[Голосовое]"),
        "messageVideoNote" => "[Кружок]".into(),
        "messageSticker" => format!("[Стикер {}]", c["sticker"]["emoji"].as_str().unwrap_or("")).replace(" ]", "]"),
        "messageContact" => "[Контакт]".into(),
        "messageLocation" | "messageVenue" => "[Место]".into(),
        "messagePoll" => format!("[Опрос] {}", ftext(&c["poll"]["question"])).trim_end().to_string(),
        "messageCall" => "[Звонок]".into(),
        _ => "[Сообщение]".into(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// private, private_groups, all
    pub chats: String,
    pub respect_mute: bool,
}

impl Model {
    fn set_state(&mut self, state: &str, hint: String) -> Effect {
        self.status.state = state.into();
        self.status.hint = hint;
        Effect::Status
    }

    fn muted(&self, chat: &Chat) -> bool {
        let m = if chat.use_default_mute {
            let scope = match chat.kind.as_str() {
                "private" => "notificationSettingsScopePrivateChats",
                "channel" => "notificationSettingsScopeChannelChats",
                _ => "notificationSettingsScopeGroupChats",
            };
            self.scope_mute.get(scope).copied().unwrap_or(0)
        } else {
            chat.mute_for
        };
        m > 0
    }

    pub fn handle(&mut self, u: &Value, p: Option<&Params>, f: &Filter, now: i64) -> Vec<Effect> {
        let mut out = Vec::new();
        match u["@type"].as_str().unwrap_or("") {
            "updateAuthorizationState" => {
                let st = &u["authorization_state"];
                let e = match st["@type"].as_str().unwrap_or("") {
                    "authorizationStateWaitTdlibParameters" => {
                        if let Some(p) = p {
                            out.push(Effect::Send(tdlib_parameters(p)));
                        }
                        self.set_state("starting", String::new())
                    }
                    "authorizationStateWaitPhoneNumber" => self.set_state("wait_phone", String::new()),
                    "authorizationStateWaitCode" => {
                        let t = st["code_info"]["type"]["@type"].as_str().unwrap_or("");
                        let hint = match t {
                            "authenticationCodeTypeTelegramMessage" => "Код пришёл сообщением в Telegram на другом устройстве",
                            "authenticationCodeTypeSms" | "authenticationCodeTypeSmsWord" | "authenticationCodeTypeSmsPhrase" => "Код пришёл по SMS",
                            "authenticationCodeTypeCall" | "authenticationCodeTypeFlashCall" | "authenticationCodeTypeMissedCall" => "Код придёт звонком",
                            "authenticationCodeTypeFragment" => "Код пришёл на Fragment",
                            "authenticationCodeTypeFirebaseAndroid" | "authenticationCodeTypeFirebaseIos" => "Код пришёл по SMS",
                            _ => "Введи код из Telegram",
                        };
                        self.set_state("wait_code", hint.into())
                    }
                    "authorizationStateWaitPassword" => {
                        let h = st["password_hint"].as_str().unwrap_or("");
                        self.set_state("wait_password", if h.is_empty() { String::new() } else { format!("Подсказка: {h}") })
                    }
                    "authorizationStateWaitEmailAddress" => self.set_state("wait_email", String::new()),
                    "authorizationStateWaitEmailCode" => {
                        let pat = st["code_info"]["email_address_pattern"].as_str().unwrap_or("");
                        self.set_state("wait_email_code", if pat.is_empty() { String::new() } else { format!("Код отправлен на {pat}") })
                    }
                    "authorizationStateWaitRegistration" => self.set_state("wait_registration", "Этот номер ещё не зарегистрирован. Создай аккаунт в официальном приложении Telegram".into()),
                    "authorizationStateWaitOtherDeviceConfirmation" => self.set_state("wait_other_device", "Подтверди вход на другом устройстве".into()),
                    "authorizationStateReady" => {
                        out.push(Effect::Send(json!({"@type": "getMe", "@extra": "me"})));
                        self.status.error.clear();
                        self.started_at = now;
                        self.set_state("ready", String::new())
                    }
                    "authorizationStateLoggingOut" | "authorizationStateClosing" => self.set_state("closing", String::new()),
                    "authorizationStateClosed" => {
                        out.push(Effect::Closed);
                        self.set_state("off", String::new())
                    }
                    _ => Effect::Status,
                };
                out.push(e);
            }
            "error" => {
                let extra = u["@extra"].as_str().unwrap_or("");
                if extra == "auth" || extra == "send" {
                    self.status.error = error_text(u["message"].as_str().unwrap_or(""));
                    out.push(Effect::Status);
                }
            }
            "user" if u["@extra"] == "me" => {
                let name = format!("{} {}", u["first_name"].as_str().unwrap_or(""), u["last_name"].as_str().unwrap_or("")).trim().to_string();
                self.status.me = name;
                out.push(Effect::Status);
            }
            "updateUser" => {
                let us = &u["user"];
                let name = format!("{} {}", us["first_name"].as_str().unwrap_or(""), us["last_name"].as_str().unwrap_or("")).trim().to_string();
                self.users.insert(num(&us["id"]), name);
            }
            "updateNewChat" => {
                let c = &u["chat"];
                let ns = &c["notification_settings"];
                self.chats.insert(
                    num(&c["id"]),
                    Chat {
                        title: c["title"].as_str().unwrap_or("").to_string(),
                        kind: chat_kind(&c["type"]),
                        use_default_mute: ns["use_default_mute_for"].as_bool().unwrap_or(true),
                        mute_for: num(&ns["mute_for"]),
                    },
                );
            }
            "updateChatTitle" => {
                if let Some(c) = self.chats.get_mut(&num(&u["chat_id"])) {
                    c.title = u["title"].as_str().unwrap_or("").to_string();
                }
            }
            "updateChatNotificationSettings" => {
                if let Some(c) = self.chats.get_mut(&num(&u["chat_id"])) {
                    let ns = &u["notification_settings"];
                    c.use_default_mute = ns["use_default_mute_for"].as_bool().unwrap_or(true);
                    c.mute_for = num(&ns["mute_for"]);
                }
            }
            "updateScopeNotificationSettings" => {
                let scope = u["scope"]["@type"].as_str().unwrap_or("").to_string();
                self.scope_mute.insert(scope, num(&u["notification_settings"]["mute_for"]));
            }
            "updateNewMessage" => {
                let m = &u["message"];
                let chat_id = num(&m["chat_id"]);
                let chat = self.chats.get(&chat_id).cloned().unwrap_or_else(|| Chat { kind: "group".into(), use_default_mute: true, ..Default::default() });
                let out_msg = m["is_outgoing"].as_bool().unwrap_or(false);
                let sender = match m["sender_id"]["@type"].as_str().unwrap_or("") {
                    "messageSenderUser" => self.users.get(&num(&m["sender_id"]["user_id"])).cloned().unwrap_or_default(),
                    "messageSenderChat" => self.chats.get(&num(&m["sender_id"]["chat_id"])).map(|c| c.title.clone()).unwrap_or_default(),
                    _ => String::new(),
                };
                let msg = Msg {
                    chat_id,
                    id: num(&m["id"]),
                    chat: if chat.title.is_empty() { sender.clone() } else { chat.title.clone() },
                    sender: if out_msg { "Ты".into() } else { sender },
                    text: content_text(&m["content"]),
                    at: num(&m["date"]) * 1000,
                    out: out_msg,
                    private: chat.kind == "private",
                };
                let wanted = match f.chats.as_str() {
                    "private" => chat.kind == "private",
                    "all" => true,
                    _ => chat.kind != "channel",
                };
                // Сообщения, полученные при догрузке после долгого перерыва, на остров не выводятся.
                let fresh = msg.at >= now - 120_000 && msg.at >= self.started_at - 5_000;
                let notify = !out_msg && wanted && fresh && !(f.respect_mute && self.muted(&chat));
                if wanted || out_msg {
                    self.recent.retain(|x| !(x.chat_id == msg.chat_id && x.id == msg.id));
                    self.recent.push(msg.clone());
                    if self.recent.len() > MAX_RECENT {
                        let extra = self.recent.len() - MAX_RECENT;
                        self.recent.drain(0..extra);
                    }
                    out.push(Effect::New(msg, notify));
                }
            }
            "updateMessageSendSucceeded" => {
                let old = num(&u["old_message_id"]);
                let m = &u["message"];
                let chat_id = num(&m["chat_id"]);
                if let Some(x) = self.recent.iter_mut().find(|x| x.chat_id == chat_id && x.id == old) {
                    x.id = num(&m["id"]);
                }
            }
            _ => {}
        }
        out
    }
}

pub fn error_text(m: &str) -> String {
    match m {
        "PHONE_NUMBER_INVALID" => "Неверный номер телефона".into(),
        "PHONE_CODE_INVALID" => "Неверный код".into(),
        "PHONE_CODE_EXPIRED" => "Код устарел, запроси новый".into(),
        "PASSWORD_HASH_INVALID" => "Неверный пароль".into(),
        "API_ID_INVALID" | "API_ID_PUBLISHED_FLOOD" => "Неверные api_id или api_hash".into(),
        "PHONE_NUMBER_BANNED" => "Этот номер заблокирован в Telegram".into(),
        m if m.starts_with("Too Many Requests") || m.contains("FLOOD_WAIT") => "Слишком много попыток, подожди и попробуй позже".into(),
        m if m.contains("Valid api_id must be provided") => "Нужен api_id".into(),
        m if m.contains("Valid api_hash must be provided") => "Нужен api_hash".into(),
        "" => "Неизвестная ошибка".into(),
        m => m.to_string(),
    }
}

// ---------- ключи ----------

pub fn keys() -> Option<(i64, String)> {
    let s = crate::secrets::get(KEYS_TARGET)?;
    let (id, hash) = s.split_once(':')?;
    let id: i64 = id.trim().parse().ok()?;
    let hash = hash.trim().to_string();
    (id > 0 && hash.len() >= 16).then_some((id, hash))
}

fn db_key() -> String {
    use base64::Engine;
    if let Some(k) = crate::secrets::get(DBKEY_TARGET) {
        return k;
    }
    let mut b = [0u8; 32];
    if getrandom::getrandom(&mut b).is_err() {
        return String::new();
    }
    let k = base64::engine::general_purpose::STANDARD.encode(b);
    let _ = crate::secrets::set(DBKEY_TARGET, "ShellPlus", &k);
    k
}

pub fn valid_hash(h: &str) -> bool {
    h.len() == 32 && h.chars().all(|c| c.is_ascii_hexdigit())
}

// ---------- клиент ----------

struct Client {
    id: i32,
    lib: imp::Lib,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);
static MODEL: Mutex<Option<Model>> = Mutex::new(None);

fn with_model<T>(f: impl FnOnce(&mut Model) -> T) -> T {
    let mut g = MODEL.lock();
    f(g.get_or_insert_with(Model::default))
}

fn dir() -> PathBuf {
    crate::config::data_dir().join("telegram")
}

fn lib_path(app: &AppHandle) -> PathBuf {
    let custom = app.state::<crate::AppState>().config.read().get_str("telegram", "lib_path");
    if !custom.trim().is_empty() {
        return PathBuf::from(custom.trim());
    }
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("tdjson.dll"))).unwrap_or_else(|| PathBuf::from("tdjson.dll"))
}

fn send(v: &Value) -> Result<(), String> {
    let g = CLIENT.lock();
    let c = g.as_ref().ok_or("Telegram не запущен")?;
    c.lib.send(c.id, &v.to_string());
    Ok(())
}

fn filter(app: &AppHandle) -> Filter {
    let st = app.state::<crate::AppState>();
    let c = st.config.read();
    Filter { chats: c.get_str("telegram", "chats"), respect_mute: c.get("telegram", "respect_mute").as_bool().unwrap_or(true) }
}

fn emit_status(app: &AppHandle) {
    let s = status_now(app);
    let _ = app.emit("tg://status", s);
}

fn status_now(app: &AppHandle) -> Status {
    let mut s = with_model(|m| m.status.clone());
    if s.state.is_empty() {
        s.state = "off".into();
    }
    s.has_keys = keys().is_some();
    let p = lib_path(app);
    s.lib = if p.exists() { p.display().to_string() } else { String::new() };
    s
}

fn on_message(app: &AppHandle, m: &Msg) {
    let (show_text, skip_focused) = {
        let st = app.state::<crate::AppState>();
        let c = st.config.read();
        (c.get("telegram", "show_text").as_bool().unwrap_or(true), c.get("telegram", "skip_when_focused").as_bool().unwrap_or(true))
    };
    if skip_focused && crate::system::foreground_exe_name().map(|e| e.to_lowercase().contains("telegram")).unwrap_or(false) {
        return;
    }
    let title = if m.private || m.sender.is_empty() || m.sender == m.chat { m.chat.clone() } else { format!("{} · {}", m.chat, m.sender) };
    let body = if show_text { m.text.clone() } else { "Новое сообщение".into() };
    let _ = app.emit("island://notify", json!({"kind": "telegram", "icon": "Send", "title": title, "body": body, "tg_chat": m.chat_id}));
}

pub fn start(app: &AppHandle) -> Result<(), String> {
    if CLIENT.lock().is_some() {
        return Ok(());
    }
    let Some((api_id, api_hash)) = keys() else {
        with_model(|m| m.status.state = "no_keys".into());
        emit_status(app);
        return Err("Сначала введи api_id и api_hash".into());
    };
    let path = lib_path(app);
    let lib = match imp::Lib::load(&path) {
        Ok(l) => l,
        Err(e) => {
            with_model(|m| {
                m.status.state = "no_lib".into();
                m.status.error = e.clone();
            });
            emit_status(app);
            return Err(e);
        }
    };
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    let _ = lib.execute(&json!({"@type": "setLogVerbosityLevel", "new_verbosity_level": 1}).to_string());
    let _ = lib.execute(
        &json!({"@type": "setLogStream", "log_stream": {"@type": "logStreamFile", "path": d.join("tdlib.log").display().to_string(), "max_file_size": 5_000_000, "redirect_stderr": false}})
            .to_string(),
    );
    let id = lib.create_client();
    let params = Params { api_id, api_hash, db_key: db_key(), dir: d, version: app.package_info().version.to_string() };
    lib.send(id, &json!({"@type": "getOption", "name": "version"}).to_string());
    with_model(|m| {
        *m = Model::default();
        m.status.state = "starting".into();
    });
    *CLIENT.lock() = Some(Client { id, lib });
    emit_status(app);
    let app = app.clone();
    std::thread::Builder::new()
        .name("telegram".into())
        .spawn(move || loop {
            let Some(text) = lib.receive(1.0) else {
                if CLIENT.lock().as_ref().map(|c| c.id) != Some(id) {
                    break;
                }
                continue;
            };
            let Ok(u) = serde_json::from_str::<Value>(&text) else { continue };
            if u["@client_id"].as_i64().is_some_and(|c| c != id as i64) {
                continue;
            }
            let f = filter(&app);
            let effects = with_model(|m| m.handle(&u, Some(&params), &f, crate::media::now_ms()));
            let mut closed = false;
            for e in effects {
                match e {
                    Effect::Send(v) => lib.send(id, &v.to_string()),
                    Effect::Status => emit_status(&app),
                    Effect::New(m, notify) => {
                        let _ = app.emit("tg://message", &m);
                        if notify {
                            on_message(&app, &m);
                        }
                    }
                    Effect::Closed => closed = true,
                }
            }
            if closed {
                let mut g = CLIENT.lock();
                if g.as_ref().map(|c| c.id) == Some(id) {
                    *g = None;
                }
                drop(g);
                emit_status(&app);
                break;
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn stop() {
    let _ = send(&json!({"@type": "close"}));
}

/// Закрывает клиент при выходе, чтобы TDLib успел записать базу.
pub fn stop_wait() {
    if CLIENT.lock().is_none() {
        return;
    }
    stop();
    for _ in 0..30 {
        if CLIENT.lock().is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

pub fn autostart(app: &AppHandle) {
    let on = app.state::<crate::AppState>().config.read().get_bool("telegram", "enabled");
    if on && keys().is_some() && lib_path(app).exists() {
        if let Err(e) = start(app) {
            tracing::warn!("Telegram не запустился: {e}");
        }
    }
}

pub fn after_config(app: &AppHandle) {
    emit_status(app);
    let on = app.state::<crate::AppState>().config.read().get_bool("telegram", "enabled");
    let running = CLIENT.lock().is_some();
    if on && !running {
        autostart(app);
    } else if !on && running {
        stop();
    }
}

// ---------- команды ----------

#[tauri::command]
pub async fn telegram_status(app: AppHandle) -> Status {
    status_now(&app)
}

#[tauri::command]
pub async fn telegram_save_keys(app: AppHandle, api_id: i64, api_hash: String) -> Result<(), String> {
    let hash = api_hash.trim();
    if api_id <= 0 {
        return Err("api_id — это число с my.telegram.org".into());
    }
    if !valid_hash(hash) {
        return Err("api_hash — это 32 символа из цифр и букв a–f".into());
    }
    crate::secrets::set(KEYS_TARGET, "ShellPlus", &format!("{api_id}:{hash}"))?;
    emit_status(&app);
    Ok(())
}

#[tauri::command]
pub async fn telegram_forget_keys(app: AppHandle) {
    crate::secrets::delete(KEYS_TARGET);
    emit_status(&app);
}

#[tauri::command]
pub async fn telegram_start(app: AppHandle) -> Result<(), String> {
    start(&app)
}

#[tauri::command]
pub async fn telegram_stop() {
    stop();
}

fn auth(v: Value) -> Result<(), String> {
    with_model(|m| m.status.error.clear());
    send(&v)
}

#[tauri::command]
pub async fn telegram_phone(phone: String) -> Result<(), String> {
    let p: String = phone.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
    if p.trim_start_matches('+').len() < 7 {
        return Err("Номер в международном формате, например +79991234567".into());
    }
    auth(json!({"@type": "setAuthenticationPhoneNumber", "@extra": "auth", "phone_number": p}))
}

#[tauri::command]
pub async fn telegram_code(code: String) -> Result<(), String> {
    let c = code.trim().to_string();
    let email = with_model(|m| m.status.state == "wait_email_code");
    if email {
        auth(json!({"@type": "checkAuthenticationEmailCode", "@extra": "auth", "code": {"@type": "emailAddressAuthenticationCode", "code": c}}))
    } else {
        auth(json!({"@type": "checkAuthenticationCode", "@extra": "auth", "code": c}))
    }
}

#[tauri::command]
pub async fn telegram_password(password: String) -> Result<(), String> {
    auth(json!({"@type": "checkAuthenticationPassword", "@extra": "auth", "password": password}))
}

#[tauri::command]
pub async fn telegram_email(email: String) -> Result<(), String> {
    auth(json!({"@type": "setAuthenticationEmailAddress", "@extra": "auth", "email_address": email.trim()}))
}

#[tauri::command]
pub async fn telegram_resend() -> Result<(), String> {
    auth(json!({"@type": "resendAuthenticationCode", "@extra": "auth"}))
}

#[tauri::command]
pub async fn telegram_logout() -> Result<(), String> {
    send(&json!({"@type": "logOut"}))
}

#[tauri::command]
pub async fn telegram_recent() -> Vec<Msg> {
    with_model(|m| m.recent.clone())
}

#[tauri::command]
pub async fn telegram_send(app: AppHandle, chat_id: i64, text: String) -> Result<(), String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(());
    }
    send(&json!({
        "@type": "sendMessage",
        "@extra": "send",
        "chat_id": chat_id,
        "input_message_content": {"@type": "inputMessageText", "text": {"@type": "formattedText", "text": t}}
    }))?;
    if app.state::<crate::AppState>().config.read().get("telegram", "read_on_reply").as_bool().unwrap_or(true) {
        let _ = read(chat_id);
    }
    Ok(())
}

fn read(chat_id: i64) -> Result<(), String> {
    let ids: Vec<i64> = with_model(|m| m.recent.iter().filter(|x| x.chat_id == chat_id && !x.out).map(|x| x.id).collect());
    if ids.is_empty() {
        return Ok(());
    }
    send(&json!({"@type": "viewMessages", "chat_id": chat_id, "message_ids": ids, "force_read": true}))
}

#[tauri::command]
pub async fn telegram_read(chat_id: i64) -> Result<(), String> {
    read(chat_id)
}

// ---------- загрузка tdjson ----------

#[cfg(windows)]
mod imp {
    use std::ffi::{c_char, c_double, c_int, CStr, CString};
    use std::path::Path;
    use windows::core::{HSTRING, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};

    type Create = unsafe extern "C" fn() -> c_int;
    type Send = unsafe extern "C" fn(c_int, *const c_char);
    type Receive = unsafe extern "C" fn(c_double) -> *const c_char;
    type Execute = unsafe extern "C" fn(*const c_char) -> *const c_char;

    #[derive(Clone, Copy)]
    pub struct Lib {
        create: Create,
        send: Send,
        receive: Receive,
        execute: Execute,
    }

    impl Lib {
        pub fn load(path: &Path) -> Result<Lib, String> {
            if !path.exists() {
                return Err(format!("Не найден {}", path.display()));
            }
            unsafe {
                let h = LoadLibraryExW(&HSTRING::from(path.as_os_str()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)
                    .map_err(|e| format!("Не удалось загрузить {}: {e}", path.display()))?;
                let f = |name: &[u8]| GetProcAddress(h, PCSTR(name.as_ptr())).ok_or_else(|| format!("В библиотеке нет функции {}", String::from_utf8_lossy(&name[..name.len() - 1])));
                Ok(Lib {
                    create: std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(f(b"td_create_client_id\0")?),
                    send: std::mem::transmute::<unsafe extern "system" fn() -> isize, Send>(f(b"td_send\0")?),
                    receive: std::mem::transmute::<unsafe extern "system" fn() -> isize, Receive>(f(b"td_receive\0")?),
                    execute: std::mem::transmute::<unsafe extern "system" fn() -> isize, Execute>(f(b"td_execute\0")?),
                })
            }
        }
        pub fn create_client(&self) -> i32 {
            unsafe { (self.create)() }
        }
        pub fn send(&self, id: i32, req: &str) {
            if let Ok(c) = CString::new(req) {
                unsafe { (self.send)(id, c.as_ptr()) }
            }
        }
        pub fn receive(&self, timeout: f64) -> Option<String> {
            unsafe {
                let p = (self.receive)(timeout);
                (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
            }
        }
        pub fn execute(&self, req: &str) -> Option<String> {
            let c = CString::new(req).ok()?;
            unsafe {
                let p = (self.execute)(c.as_ptr());
                (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    #[derive(Clone, Copy)]
    pub struct Lib;
    impl Lib {
        pub fn load(_path: &Path) -> Result<Lib, String> {
            Err("Telegram работает только в Windows".into())
        }
        pub fn create_client(&self) -> i32 {
            0
        }
        pub fn send(&self, _id: i32, _req: &str) {}
        pub fn receive(&self, _timeout: f64) -> Option<String> {
            None
        }
        pub fn execute(&self, _req: &str) -> Option<String> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filt() -> Filter {
        Filter { chats: "private_groups".into(), respect_mute: true }
    }

    fn feed(m: &mut Model, v: Value) -> Vec<Effect> {
        m.handle(&v, None, &filt(), 1_000_000_000)
    }

    #[test]
    fn auth_flow_states() {
        let mut m = Model::default();
        let p = Params { api_id: 1, api_hash: "a".repeat(32), db_key: String::new(), dir: PathBuf::from("x"), version: "1".into() };
        let e = m.handle(&json!({"@type":"updateAuthorizationState","authorization_state":{"@type":"authorizationStateWaitTdlibParameters"}}), Some(&p), &filt(), 0);
        assert!(matches!(&e[0], Effect::Send(v) if v["@type"] == "setTdlibParameters" && v["api_id"] == 1));
        feed(&mut m, json!({"@type":"updateAuthorizationState","authorization_state":{"@type":"authorizationStateWaitCode","code_info":{"type":{"@type":"authenticationCodeTypeSms"}}}}));
        assert_eq!(m.status.state, "wait_code");
        assert_eq!(m.status.hint, "Код пришёл по SMS");
        feed(&mut m, json!({"@type":"updateAuthorizationState","authorization_state":{"@type":"authorizationStateWaitPassword","password_hint":"кот"}}));
        assert_eq!(m.status.hint, "Подсказка: кот");
        feed(&mut m, json!({"@type":"error","@extra":"auth","code":400,"message":"PASSWORD_HASH_INVALID"}));
        assert_eq!(m.status.error, "Неверный пароль");
        let e = feed(&mut m, json!({"@type":"updateAuthorizationState","authorization_state":{"@type":"authorizationStateReady"}}));
        assert!(e.iter().any(|x| matches!(x, Effect::Send(v) if v["@type"] == "getMe")));
        assert!(m.status.error.is_empty());
    }

    fn setup(m: &mut Model) {
        feed(m, json!({"@type":"updateUser","user":{"id":7,"first_name":"Маша","last_name":""}}));
        feed(m, json!({"@type":"updateNewChat","chat":{"id":7,"title":"Маша","type":{"@type":"chatTypePrivate","user_id":7},"notification_settings":{"use_default_mute_for":true,"mute_for":0}}}));
        feed(m, json!({"@type":"updateNewChat","chat":{"id":-100,"title":"Новости","type":{"@type":"chatTypeSupergroup","is_channel":true},"notification_settings":{"use_default_mute_for":true,"mute_for":0}}}));
        feed(m, json!({"@type":"updateNewChat","chat":{"id":-200,"title":"Группа","type":{"@type":"chatTypeBasicGroup"},"notification_settings":{"use_default_mute_for":false,"mute_for":3600}}}));
    }

    fn msg(chat: i64, id: i64, sender: i64, text: &str, date: i64) -> Value {
        json!({"@type":"updateNewMessage","message":{"id":id,"chat_id":chat,"is_outgoing":false,"date":date,"sender_id":{"@type":"messageSenderUser","user_id":sender},"content":{"@type":"messageText","text":{"@type":"formattedText","text":text}}}})
    }

    #[test]
    fn new_messages_are_filtered() {
        let mut m = Model::default();
        setup(&mut m);
        let now_s = 1_000_000;
        let e = feed(&mut m, msg(7, 1, 7, "привет", now_s));
        assert_eq!(e, vec![Effect::New(Msg { chat_id: 7, id: 1, chat: "Маша".into(), sender: "Маша".into(), text: "привет".into(), at: now_s * 1000, out: false, private: true }, true)]);
        // канал не входит в «личные и группы»
        assert!(feed(&mut m, msg(-100, 2, 7, "пост", now_s)).is_empty());
        // заглушённая группа попадает в список, но без карточки
        let e = feed(&mut m, msg(-200, 3, 7, "в группе", now_s));
        assert!(matches!(&e[0], Effect::New(_, false)));
        // старое сообщение без карточки
        let e = feed(&mut m, msg(7, 4, 7, "давно", now_s - 3600));
        assert!(matches!(&e[0], Effect::New(_, false)));
        assert_eq!(m.recent.len(), 3);
    }

    #[test]
    fn content_labels() {
        assert_eq!(content_text(&json!({"@type":"messagePhoto","caption":{"text":"море"}})), "[Фото] море");
        assert_eq!(content_text(&json!({"@type":"messageSticker","sticker":{"emoji":"🙂"}})), "[Стикер 🙂]");
        assert_eq!(content_text(&json!({"@type":"messageSticker","sticker":{}})), "[Стикер]");
        assert_eq!(content_text(&json!({"@type":"messagePoll","poll":{"question":{"text":"Куда?"}}})), "[Опрос] Куда?");
        assert_eq!(content_text(&json!({"@type":"messageDocument","document":{"file_name":"a.pdf"},"caption":{"text":""}})), "[Файл a.pdf]");
    }

    #[test]
    fn hash_check() {
        assert!(valid_hash("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_hash("123"));
        assert!(!valid_hash("0123456789abcdef0123456789abcdeg"));
        assert_eq!(num(&json!("42")), 42);
    }
}
