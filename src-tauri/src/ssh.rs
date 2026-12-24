//! SSH и SFTP: терминал, команды, файлы серверов, правка файла на месте.
//! Пароли и фразы ключей лежат в Диспетчере учётных данных Windows (модуль secrets).
//! Ключ сервера проверяется: при первом подключении пользователь подтверждает отпечаток.

use crate::config::{config_dir, data_dir};
use crate::{secrets, AppState};
use base64::Engine;
use russh::client;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::ChannelMsg;
use russh_sftp::client::SftpSession;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex};

type R<T> = Result<T, String>;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Server {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    #[serde(default = "default_auth")]
    pub auth: String,
    #[serde(default)]
    pub key_path: String,
}

fn default_port() -> u16 {
    22
}
fn default_auth() -> String {
    "password".into()
}

#[derive(Default)]
pub struct SshState {
    sessions: Mutex<HashMap<String, Arc<client::Handle<Client>>>>,
    sftp: Mutex<HashMap<String, Arc<SftpSession>>>,
    terms: parking_lot::Mutex<HashMap<String, mpsc::UnboundedSender<TermCmd>>>,
    edits: parking_lot::Mutex<HashMap<PathBuf, notify::RecommendedWatcher>>,
}

impl SshState {
    pub async fn reset(&self) {
        self.sftp.lock().await.clear();
        self.sessions.lock().await.clear();
    }
}

pub enum TermCmd {
    Data(Vec<u8>),
    Resize(u32, u32),
    Close,
}

// ---------------- Известные ключи серверов ----------------

fn known_path() -> PathBuf {
    config_dir().join("known_hosts.json")
}

fn known_hosts() -> HashMap<String, String> {
    std::fs::read_to_string(known_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn host_key(s: &Server) -> String {
    format!("{}:{}", s.host, s.port)
}

pub fn trust(s: &Server, fingerprint: &str) -> R<()> {
    let mut k = known_hosts();
    k.insert(host_key(s), fingerprint.to_string());
    let text = serde_json::to_string_pretty(&k).map_err(|e| e.to_string())?;
    crate::config::write_atomic(&known_path(), &text)
}

pub struct Client {
    expected: Option<String>,
    seen: Arc<parking_lot::Mutex<Option<String>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let fp = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.fingerprint(HashAlg::Sha256).to_string(),
            PublicKeyOrCertificate::Certificate(c) => c.public_key().fingerprint(HashAlg::Sha256).to_string(),
        };
        *self.seen.lock() = Some(fp.clone());
        Ok(self.expected.as_deref() == Some(fp.as_str()))
    }
}

// ---------------- Подключение ----------------

pub fn find_server(app: &AppHandle, id_or_name: &str) -> R<Server> {
    let list = app.state::<AppState>().config.read().get("servers", "list");
    let arr = list.as_array().cloned().unwrap_or_default();
    let v = arr
        .iter()
        .find(|s| s["id"].as_str() == Some(id_or_name))
        .or_else(|| arr.iter().find(|s| s["name"].as_str().map(|n| n.eq_ignore_ascii_case(id_or_name)).unwrap_or(false)))
        .ok_or_else(|| format!("Сервер «{id_or_name}» не найден в настройках"))?;
    serde_json::from_value(v.clone()).map_err(|e| format!("Сервер записан с ошибкой: {e}"))
}

fn default_keys() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default().join(".ssh");
    vec![home.join("id_ed25519"), home.join("id_ecdsa"), home.join("id_rsa")]
}

async fn connect(s: &Server) -> R<client::Handle<Client>> {
    let seen = Arc::new(parking_lot::Mutex::new(None));
    let expected = known_hosts().get(&host_key(s)).cloned();
    let handler = Client { expected: expected.clone(), seen: seen.clone() };
    let mut cfg = client::Config::default();
    cfg.inactivity_timeout = Some(Duration::from_secs(3600));
    cfg.keepalive_interval = Some(Duration::from_secs(25));
    cfg.keepalive_max = 4;
    let config = Arc::new(cfg);
    let fut = client::connect(config, (s.host.as_str(), s.port), handler);
    let res = tokio::time::timeout(Duration::from_secs(15), fut).await.map_err(|_| format!("{}: сервер не отвечает", s.host))?;
    let mut h = match res {
        Ok(h) => h,
        Err(e) => {
            if let Some(fp) = seen.lock().clone() {
                return Err(match expected {
                    // Структурированная ошибка: интерфейс покажет диалог с отпечатком.
                    None => format!("hostkey-unknown|{fp}"),
                    Some(old) if old != fp => format!("hostkey-changed|{old}|{fp}"),
                    _ => format!("{}: {e}", s.host),
                });
            }
            return Err(format!("Не удалось подключиться к {}: {e}", s.host));
        }
    };
    let user = if s.user.is_empty() { "root".to_string() } else { s.user.clone() };
    let secret = secrets::get(&secrets::target(&s.id));
    let ok = if s.auth == "key" {
        let paths: Vec<PathBuf> = if s.key_path.trim().is_empty() {
            default_keys().into_iter().filter(|p| p.exists()).collect()
        } else {
            vec![PathBuf::from(expand_home(&s.key_path))]
        };
        if paths.is_empty() {
            return Err("Не найден ключ: укажи путь к ключу в настройках сервера".into());
        }
        let mut ok = false;
        for p in paths {
            let key = russh::keys::load_secret_key(&p, secret.as_deref()).map_err(|e| {
                if secret.is_none() {
                    format!("Ключ {} не открылся: возможно, нужна фраза-пароль ({e})", p.display())
                } else {
                    format!("Ключ {} не открылся: {e}", p.display())
                }
            })?;
            let hash = h.best_supported_rsa_hash().await.ok().flatten().flatten();
            let r = h
                .authenticate_publickey(user.clone(), PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await
                .map_err(|e| e.to_string())?;
            if r.success() {
                ok = true;
                break;
            }
        }
        ok
    } else {
        let pw = secret.ok_or("Пароль не сохранён: введи его в настройках сервера")?;
        h.authenticate_password(user.clone(), pw).await.map_err(|e| e.to_string())?.success()
    };
    if !ok {
        return Err(format!("Сервер {} не принял вход пользователя {user}", s.host));
    }
    Ok(h)
}

fn expand_home(p: &str) -> String {
    if let Some(rest) = p.strip_prefix("~") {
        return format!("{}{}", dirs::home_dir().unwrap_or_default().display(), rest);
    }
    p.to_string()
}

async fn session(app: &AppHandle, s: &Server) -> R<Arc<client::Handle<Client>>> {
    let st = app.state::<AppState>();
    {
        let map = st.ext.ssh.sessions.lock().await;
        if let Some(h) = map.get(&s.id) {
            if !h.is_closed() {
                return Ok(h.clone());
            }
        }
    }
    let h = Arc::new(connect(s).await?);
    st.ext.ssh.sessions.lock().await.insert(s.id.clone(), h.clone());
    st.ext.ssh.sftp.lock().await.remove(&s.id);
    Ok(h)
}

/// Выполнить команду и вернуть вывод (stdout + stderr).
pub async fn exec(app: &AppHandle, s: &Server, command: &str) -> R<(i64, String)> {
    let h = session(app, s).await?;
    let mut ch = h.channel_open_session().await.map_err(|e| e.to_string())?;
    ch.exec(true, command).await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut code = -1i64;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(left, ch.wait()).await {
            Err(_) => return Err("Команда выполняется дольше 90 секунд — открой её в терминале".into()),
            Ok(None) => break,
            Ok(Some(ChannelMsg::Data { data })) | Ok(Some(ChannelMsg::ExtendedData { data, .. })) => {
                out.extend_from_slice(&data);
                if out.len() > 4 * 1024 * 1024 {
                    break;
                }
            }
            Ok(Some(ChannelMsg::ExitStatus { exit_status })) => code = exit_status as i64,
            Ok(Some(_)) => {}
        }
    }
    Ok((code, String::from_utf8_lossy(&out).into_owned()))
}

pub async fn run_command(app: &AppHandle, server: &str, command: &str) -> R<String> {
    let s = find_server(app, server)?;
    let (code, out) = exec(app, &s, command).await?;
    if code != 0 && code != -1 {
        return Err(format!("Команда завершилась с кодом {code}: {}", out.trim()));
    }
    Ok(out)
}

// ---------------- Терминал ----------------

pub async fn term_open(app: &AppHandle, server: &str, cols: u32, rows: u32, command: Option<String>) -> R<String> {
    let s = find_server(app, server)?;
    let h = session(app, &s).await?;
    let ch = h.channel_open_session().await.map_err(|e| e.to_string())?;
    ch.request_pty(true, "xterm-256color", cols, rows, 0, 0, &[]).await.map_err(|e| e.to_string())?;
    match &command {
        Some(c) if !c.trim().is_empty() => ch.exec(true, c.as_str()).await.map_err(|e| e.to_string())?,
        _ => ch.request_shell(true).await.map_err(|e| e.to_string())?,
    }
    let id = format!("t{:x}", crate::media::now_ms() ^ (rand_u32() as i64));
    let (tx, mut rx) = mpsc::unbounded_channel::<TermCmd>();
    app.state::<AppState>().ext.ssh.terms.lock().insert(id.clone(), tx);
    let (mut read, write) = ch.split();
    let app2 = app.clone();
    let tid = id.clone();
    tauri::async_runtime::spawn(async move {
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut status: Option<i64> = None;
        loop {
            tokio::select! {
                msg = read.wait() => match msg {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        let _ = app2.emit("ssh://data", json!({"id": tid, "data": b64.encode(&data[..])}));
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status as i64),
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                    _ => {}
                },
                cmd = rx.recv() => match cmd {
                    Some(TermCmd::Data(d)) => { let _ = write.data(&d[..]).await; }
                    Some(TermCmd::Resize(c, r)) => { let _ = write.window_change(c, r, 0, 0).await; }
                    Some(TermCmd::Close) | None => { let _ = write.close().await; break; }
                }
            }
        }
        app2.state::<AppState>().ext.ssh.terms.lock().remove(&tid);
        let _ = app2.emit("ssh://closed", json!({"id": tid, "status": status}));
    });
    Ok(id)
}

fn rand_u32() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(crate::media::now_ms() as u64);
    h.finish() as u32
}

pub fn term_send(app: &AppHandle, id: &str, cmd: TermCmd) -> R<()> {
    let st = app.state::<AppState>();
    let terms = st.ext.ssh.terms.lock();
    let tx = terms.get(id).ok_or("Терминал закрыт")?;
    tx.send(cmd).map_err(|_| "Терминал закрыт".to_string())
}

// ---------------- SFTP ----------------

async fn sftp(app: &AppHandle, s: &Server) -> R<Arc<SftpSession>> {
    let st = app.state::<AppState>();
    if let Some(sf) = st.ext.ssh.sftp.lock().await.get(&s.id) {
        return Ok(sf.clone());
    }
    let h = session(app, s).await?;
    let ch = h.channel_open_session().await.map_err(|e| e.to_string())?;
    ch.request_subsystem(true, "sftp").await.map_err(|e| e.to_string())?;
    let sf = Arc::new(SftpSession::new(ch.into_stream()).await.map_err(|e| format!("SFTP недоступен: {e}"))?);
    st.ext.ssh.sftp.lock().await.insert(s.id.clone(), sf.clone());
    Ok(sf)
}

/// Повторяет операцию один раз с новым соединением, если старое оборвалось.
async fn with_sftp<T, F, Fut>(app: &AppHandle, server: &str, f: F) -> R<T>
where
    F: Fn(Arc<SftpSession>) -> Fut,
    Fut: std::future::Future<Output = R<T>>,
{
    let s = find_server(app, server)?;
    let sf = sftp(app, &s).await?;
    match f(sf).await {
        Ok(v) => Ok(v),
        Err(e) if e.contains("closed") || e.contains("Session") || e.contains("timeout") => {
            let st = app.state::<AppState>();
            st.ext.ssh.sftp.lock().await.remove(&s.id);
            st.ext.ssh.sessions.lock().await.remove(&s.id);
            let sf = sftp(app, &s).await?;
            f(sf).await
        }
        Err(e) => Err(e),
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub perms: String,
    pub owner: String,
}

fn perm_string(mode: u32, is_dir: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_dir { 'd' } else { '-' });
    for shift in [6, 3, 0] {
        let b = (mode >> shift) & 7;
        s.push(if b & 4 != 0 { 'r' } else { '-' });
        s.push(if b & 2 != 0 { 'w' } else { '-' });
        s.push(if b & 1 != 0 { 'x' } else { '-' });
    }
    s
}

pub async fn sftp_list(app: &AppHandle, server: &str, path: &str) -> R<Value> {
    let path = path.to_string();
    with_sftp(app, server, |sf| {
        let path = path.clone();
        async move {
            let real = sf.canonicalize(if path.is_empty() { ".".to_string() } else { path.clone() }).await.map_err(|e| e.to_string())?;
            let real = real.clone();
            let rd = sf.read_dir(real.clone()).await.map_err(|e| e.to_string())?;
            let mut entries = vec![];
            for e in rd {
                let name = e.file_name().clone();
                if name == "." || name == ".." {
                    continue;
                }
                let m = e.metadata();
                let is_dir = e.file_type().is_dir();
                entries.push(Entry {
                    name,
                    is_dir,
                    size: m.size.unwrap_or(0),
                    mtime: m.mtime.unwrap_or(0) as i64,
                    perms: m.permissions.map(|p| perm_string(p, is_dir)).unwrap_or_default(),
                    owner: match (&m.user, m.uid) {
                        (Some(u), _) if !u.is_empty() => u.clone(),
                        (_, Some(uid)) => uid.to_string(),
                        _ => String::new(),
                    },
                });
            }
            sort_entries(&mut entries);
            Ok(json!({"path": real, "entries": entries}))
        }
    })
    .await
}

fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
}

pub fn join_remote(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

pub async fn sftp_op(app: &AppHandle, server: &str, op: &str, a: &str, b: &str) -> R<()> {
    let (op, a, b) = (op.to_string(), a.to_string(), b.to_string());
    with_sftp(app, server, |sf| {
        let (op, a, b) = (op.clone(), a.clone(), b.clone());
        async move {
            let r = match op.as_str() {
                "mkdir" => sf.create_dir(a).await,
                "rm" => sf.remove_file(a).await,
                "rmdir" => sf.remove_dir(a).await,
                "rename" => sf.rename(a, b).await,
                "chmod" => {
                    let mode = u32::from_str_radix(b.trim(), 8).map_err(|_| "Права в восьмеричном виде, например 644".to_string())?;
                    let mut attrs = sf.metadata(a.clone()).await.map_err(|e| e.to_string())?;
                    let kind = attrs.permissions.unwrap_or(0) & 0o170000;
                    attrs.permissions = Some(kind | mode);
                    attrs.size = None;
                    sf.set_metadata(a, attrs).await
                }
                _ => return Err("Неизвестная операция".into()),
            };
            r.map_err(|e| e.to_string())
        }
    })
    .await
}

/// Рекурсивное удаление папки на сервере.
pub async fn sftp_rm_rf(app: &AppHandle, server: &str, path: &str) -> R<()> {
    let s = find_server(app, server)?;
    let sf = sftp(app, &s).await?;
    let mut stack = vec![(path.to_string(), false)];
    while let Some((p, visited)) = stack.pop() {
        if visited {
            sf.remove_dir(p).await.map_err(|e| e.to_string())?;
            continue;
        }
        stack.push((p.clone(), true));
        for e in sf.read_dir(p.clone()).await.map_err(|e| e.to_string())? {
            let name = e.file_name().clone();
            if name == "." || name == ".." {
                continue;
            }
            let full = join_remote(&p, &name);
            if e.file_type().is_dir() {
                stack.push((full, false));
            } else {
                sf.remove_file(full).await.map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

struct Progress<'a> {
    app: &'a AppHandle,
    id: &'a str,
    total: u64,
    done: u64,
    last: Instant,
    started: Instant,
}

impl Progress<'_> {
    fn tick(&mut self, n: u64, name: &str, force: bool) {
        self.done += n;
        if force || self.last.elapsed() > Duration::from_millis(200) {
            self.last = Instant::now();
            let secs = self.started.elapsed().as_secs_f64().max(0.001);
            let _ = self.app.emit(
                "sftp://progress",
                json!({"id": self.id, "done": self.done, "total": self.total, "name": name, "speed": (self.done as f64 / secs) as u64}),
            );
        }
    }
}

async fn remote_size(sf: &SftpSession, path: &str) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_string()];
    while let Some(p) = stack.pop() {
        match sf.metadata(p.clone()).await {
            Ok(m) if m.is_dir() => {
                if let Ok(rd) = sf.read_dir(p.clone()).await {
                    for e in rd {
                        let name = e.file_name().clone();
                        if name != "." && name != ".." {
                            stack.push(join_remote(&p, &name));
                        }
                    }
                }
            }
            Ok(m) => total += m.size.unwrap_or(0),
            Err(_) => {}
        }
    }
    total
}

fn local_size(p: &Path) -> u64 {
    if p.is_dir() {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| local_size(&e.path())).sum()).unwrap_or(0)
    } else {
        p.metadata().map(|m| m.len()).unwrap_or(0)
    }
}

pub async fn download(app: &AppHandle, server: &str, remote: &str, local_dir: &str, id: &str) -> R<String> {
    let s = find_server(app, server)?;
    let sf = sftp(app, &s).await?;
    let total = remote_size(&sf, remote).await;
    let mut pr = Progress { app, id, total, done: 0, last: Instant::now(), started: Instant::now() };
    let name = remote.trim_end_matches('/').rsplit('/').next().unwrap_or("file").to_string();
    let dest = Path::new(local_dir).join(&name);
    let mut stack = vec![(remote.to_string(), dest.clone())];
    while let Some((r, l)) = stack.pop() {
        let m = sf.metadata(r.clone()).await.map_err(|e| e.to_string())?;
        if m.is_dir() {
            tokio::fs::create_dir_all(&l).await.map_err(|e| e.to_string())?;
            for e in sf.read_dir(r.clone()).await.map_err(|e| e.to_string())? {
                let n = e.file_name().clone();
                if n != "." && n != ".." {
                    stack.push((join_remote(&r, &n), l.join(&n)));
                }
            }
        } else {
            let mut src = sf.open(r.clone()).await.map_err(|e| e.to_string())?;
            let mut dst = tokio::fs::File::create(&l).await.map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let n = src.read(&mut buf).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                dst.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
                pr.tick(n as u64, &n_name(&r), false);
            }
            dst.flush().await.map_err(|e| e.to_string())?;
        }
    }
    pr.tick(0, &name, true);
    Ok(dest.display().to_string())
}

fn n_name(p: &str) -> String {
    p.rsplit(['/', '\\']).next().unwrap_or(p).to_string()
}

pub async fn upload(app: &AppHandle, server: &str, local: &str, remote_dir: &str, id: &str) -> R<String> {
    let s = find_server(app, server)?;
    let sf = sftp(app, &s).await?;
    let local = PathBuf::from(local);
    let total = local_size(&local);
    let mut pr = Progress { app, id, total, done: 0, last: Instant::now(), started: Instant::now() };
    let name = local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let dest = join_remote(remote_dir, &name);
    let mut stack = vec![(local.clone(), dest.clone())];
    while let Some((l, r)) = stack.pop() {
        if l.is_dir() {
            let _ = sf.create_dir(r.clone()).await; // уже есть — не страшно
            for e in std::fs::read_dir(&l).map_err(|e| e.to_string())?.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                stack.push((e.path(), join_remote(&r, &n)));
            }
        } else {
            upload_file(&sf, &l, &r, Some(&mut pr)).await?;
        }
    }
    pr.tick(0, &name, true);
    Ok(dest)
}

async fn upload_file(sf: &SftpSession, local: &Path, remote: &str, mut pr: Option<&mut Progress<'_>>) -> R<()> {
    let mut src = tokio::fs::File::open(local).await.map_err(|e| e.to_string())?;
    let mut dst = sf.create(remote.to_string()).await.map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 256 * 1024];
    let name = n_name(remote);
    loop {
        let n = src.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
        if let Some(p) = pr.as_deref_mut() {
            p.tick(n as u64, &name, false);
        }
    }
    dst.shutdown().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Правка на месте: скачать во временную папку, открыть в редакторе, при сохранении залить обратно.
pub async fn edit(app: &AppHandle, server: &str, remote: &str) -> R<String> {
    use notify::{RecursiveMode, Watcher};
    let s = find_server(app, server)?;
    let sf = sftp(app, &s).await?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&format!("{}|{remote}", s.id), &mut h);
    let dir = data_dir().join("edit").join(format!("{:016x}", std::hash::Hasher::finish(&h)));
    tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
    let local = dir.join(n_name(remote));
    {
        let mut src = sf.open(remote.to_string()).await.map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        src.read_to_end(&mut data).await.map_err(|e| e.to_string())?;
        tokio::fs::write(&local, &data).await.map_err(|e| e.to_string())?;
    }
    // Слежение за файлом: при сохранении — загрузка на сервер.
    let st = app.state::<AppState>();
    if !st.ext.ssh.edits.lock().contains_key(&local) {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut w = notify::recommended_watcher(tx).map_err(|e| e.to_string())?;
        w.watch(&dir, RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
        st.ext.ssh.edits.lock().insert(local.clone(), w);
        let app2 = app.clone();
        let local2 = local.clone();
        let remote2 = remote.to_string();
        let server2 = s.id.clone();
        std::thread::spawn(move || {
            let mut last_sig = file_sig(&local2);
            while let Ok(ev) = rx.recv() {
                let Ok(ev) = ev else { continue };
                if !ev.paths.iter().any(|p| p.file_name() == local2.file_name()) {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(350));
                while rx.try_recv().is_ok() {}
                let sig = file_sig(&local2);
                if sig == last_sig {
                    continue;
                }
                last_sig = sig;
                let (app3, l, r, sv) = (app2.clone(), local2.clone(), remote2.clone(), server2.clone());
                tauri::async_runtime::block_on(async move {
                    let res = async {
                        let s = find_server(&app3, &sv)?;
                        let sf = sftp(&app3, &s).await?;
                        upload_file(&sf, &l, &r, None).await
                    }
                    .await;
                    let _ = match res {
                        Ok(()) => app3.emit("island://notify", json!({"kind": "upload", "title": "Загружено", "body": n_name(&r)})),
                        Err(e) => app3.emit("island://notify", json!({"kind": "error", "title": "Не загрузилось", "body": e})),
                    };
                });
            }
        });
    }
    open_in_editor(app, &local)?;
    Ok(local.display().to_string())
}

fn file_sig(p: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

fn open_in_editor(app: &AppHandle, path: &Path) -> R<()> {
    let editor = app.state::<AppState>().config.read().get_str("servers", "editor");
    let p = path.display().to_string();
    match editor.trim() {
        "" | "default" => crate::system::imp::shell_execute(&p, "", "open", "", true),
        "code" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                std::process::Command::new("cmd.exe")
                    .args(["/C", "code", &p])
                    .creation_flags(crate::system::imp::CREATE_NO_WINDOW)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| format!("VS Code не запустился: {e}"))
            }
            #[cfg(not(windows))]
            {
                std::process::Command::new("code").arg(&p).spawn().map(|_| ()).map_err(|e| e.to_string())
            }
        }
        other => std::process::Command::new(other).arg(&p).spawn().map(|_| ()).map_err(|e| format!("Редактор не запустился: {e}")),
    }
}

// ---------------- Локальные файлы ----------------

pub fn local_list(path: &str) -> R<Value> {
    let p = if path.is_empty() { dirs::home_dir().unwrap_or_default() } else { PathBuf::from(path) };
    let mut entries = vec![];
    for e in std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // Скрытые и системные файлы не показываем.
            if m.file_attributes() & 0x6 != 0 {
                continue;
            }
        }
        entries.push(Entry {
            is_dir: m.is_dir(),
            size: if m.is_dir() { 0 } else { m.len() },
            mtime: m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0),
            perms: String::new(),
            owner: String::new(),
            name,
        });
    }
    sort_entries(&mut entries);
    let parent = p.parent().map(|x| x.display().to_string());
    Ok(json!({"path": p.display().to_string(), "parent": parent, "entries": entries, "drives": drives()}))
}

fn drives() -> Vec<String> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z').map(|c| format!("{}:\\", c as char)).filter(|d| Path::new(d).exists()).collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}

// ---------------- Состояние сервера ----------------

pub async fn status(app: &AppHandle, server: &str) -> R<Value> {
    let s = find_server(app, server)?;
    let t0 = Instant::now();
    let addr = format!("{}:{}", s.host, s.port);
    let online = tokio::time::timeout(Duration::from_secs(4), tokio::net::TcpStream::connect(addr)).await.map(|r| r.is_ok()).unwrap_or(false);
    let latency = t0.elapsed().as_millis() as u64;
    let mut disk = Value::Null;
    if online {
        if let Ok((_, out)) = exec(app, &s, "df -hP / | tail -1").await {
            let parts: Vec<&str> = out.split_whitespace().collect();
            if parts.len() >= 5 {
                disk = json!({"size": parts[1], "used": parts[2], "free": parts[3], "percent": parts[4]});
            }
        }
    }
    Ok(json!({"id": s.id, "online": online, "latency_ms": latency, "disk": disk}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perms() {
        assert_eq!(perm_string(0o755, true), "drwxr-xr-x");
        assert_eq!(perm_string(0o644, false), "-rw-r--r--");
    }

    #[test]
    fn join() {
        assert_eq!(join_remote("/etc", "nginx"), "/etc/nginx");
        assert_eq!(join_remote("/", "etc"), "/etc");
    }

    #[test]
    fn server_defaults() {
        let s: Server = serde_json::from_value(json!({"id": "a", "host": "h"})).unwrap();
        assert_eq!(s.port, 22);
        assert_eq!(s.auth, "password");
    }
}
