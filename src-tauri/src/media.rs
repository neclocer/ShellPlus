//! Музыка через системный медиасеанс Windows (SMTC): видит Яндекс Музыку, Spotify,
//! браузер, AIMP и всё, что показывает трек в регуляторе громкости Windows.

use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct MediaState {
    pub available: bool,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Позиция на момент `updated_at` (мс). Интерфейс сам досчитывает её, пока трек играет.
    pub position_ms: i64,
    pub duration_ms: i64,
    /// Unix-время замера позиции, мс.
    pub updated_at: i64,
    /// Обложка как data:URL, если есть.
    pub cover: Option<String>,
    /// Ключ трека для кэша и сравнения.
    pub track_key: String,
}

#[derive(Debug, Clone)]
pub enum MediaCmd {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Seek(i64),
}

impl MediaCmd {
    pub fn parse(cmd: &str, arg: Option<i64>) -> Option<MediaCmd> {
        Some(match cmd {
            "toggle" => MediaCmd::Toggle,
            "play" => MediaCmd::Play,
            "pause" => MediaCmd::Pause,
            "next" => MediaCmd::Next,
            "prev" => MediaCmd::Prev,
            "seek" => MediaCmd::Seek(arg?),
            _ => return None,
        })
    }
}

pub struct MediaHandle {
    pub tx: Sender<MediaCmd>,
    pub state: std::sync::Arc<parking_lot::Mutex<MediaState>>,
}

pub fn start(app: AppHandle) -> MediaHandle {
    let (tx, rx) = channel();
    let state = std::sync::Arc::new(parking_lot::Mutex::new(MediaState::default()));
    let st = state.clone();
    std::thread::Builder::new()
        .name("media".into())
        .spawn(move || worker(app, rx, st))
        .expect("media thread");
    MediaHandle { tx, state }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Существенно ли изменилось состояние (чтобы не дёргать окна каждую секунду).
fn differs(a: &MediaState, b: &MediaState) -> bool {
    if a.available != b.available
        || a.track_key != b.track_key
        || a.playing != b.playing
        || a.duration_ms != b.duration_ms
        || a.cover.is_some() != b.cover.is_some()
    {
        return true;
    }
    // Позиция: сравниваем с тем, что досчитал бы интерфейс.
    let predicted = if a.playing { a.position_ms + (b.updated_at - a.updated_at) } else { a.position_ms };
    (predicted - b.position_ms).abs() > 1500
}

#[cfg(windows)]
fn worker(app: AppHandle, rx: Receiver<MediaCmd>, shared: std::sync::Arc<parking_lot::Mutex<MediaState>>) {
    use std::time::Duration;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let manager = loop {
        match Manager::RequestAsync().and_then(|op| op.join()) {
            Ok(m) => {
                tracing::info!("музыка: подключился к системным медиасессиям (SMTC)");
                break m;
            }
            Err(e) => {
                tracing::warn!("SMTC недоступен: {e}");
                std::thread::sleep(Duration::from_secs(10));
            }
        }
    };
    let mut last = MediaState::default();
    let mut cover_cache: (String, Option<String>) = (String::new(), None);
    loop {
        let wait = if last.playing { 700 } else { 1200 };
        match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(cmd) => {
                if let Err(e) = win::control(&manager, cmd) {
                    // Код 0 значит «сейчас ничего не играет» (нет активного сеанса), это не ошибка.
                    if e.code().is_ok() {
                        tracing::debug!("управление музыкой: нет активного плеера");
                    } else {
                        tracing::warn!("управление музыкой: {e}");
                    }
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        let mut cur = win::read(&manager).unwrap_or_default();
        if cur.available {
            if cover_cache.0 != cur.track_key {
                cover_cache = (cur.track_key.clone(), win::cover(&manager).ok().flatten());
            }
            cur.cover = cover_cache.1.clone();
        }
        if differs(&last, &cur) {
            *shared.lock() = cur.clone();
            let _ = app.emit("media://state", &cur);
            last = cur;
        } else {
            // Тихо обновляем позицию в общем состоянии.
            *shared.lock() = cur;
        }
    }
}

/// Похоже ли это на песню, а не на голосовое или уведомление из мессенджера.
pub fn looks_like_track(app: &str, title: &str, duration_ms: i64) -> bool {
    let a = app.to_lowercase();
    let messenger = ["telegram", "whatsapp", "discord", "viber", "skype", "teams", "vk messenger", "signal"].iter().any(|m| a.contains(m));
    let t = title.to_lowercase();
    // «сегодня в 18:14», «вчера в 9:03», «today at 6:14 pm»
    let timestamp_title = ["сегодня в ", "вчера в ", "today at ", "yesterday at "].iter().any(|p| t.contains(p));
    if title.trim().is_empty() || timestamp_title && duration_ms < 1000 {
        return false;
    }
    if duration_ms >= 1000 {
        return !(messenger && timestamp_title);
    }
    // Длительность неизвестна: верим только плеерам, мессенджерам — нет.
    !messenger
        && ["spotify", "music", "yandex", "deezer", "soundcloud", "tidal", "aimp", "foobar", "winamp", "vlc", "itunes", "chrome", "msedge", "firefox", "opera", "browser"]
            .iter()
            .any(|p| a.contains(p))
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::Interface;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::DataReader;
    use windows_future::IAsyncOperation;

    const EPOCH_DIFF_100NS: i64 = 116_444_736_000_000_000;

    /// Сеанс, который показываем: текущий, если это настоящий трек, иначе первый трек среди остальных.
    /// Голосовые и уведомления из мессенджеров (длительность 0) песнями не считаются.
    fn pick(m: &Manager) -> windows::core::Result<Session> {
        let mut cands = vec![];
        if let Ok(s) = m.GetCurrentSession() {
            cands.push(s);
        }
        if let Ok(list) = m.GetSessions() {
            for s in list {
                cands.push(s);
            }
        }
        for s in cands {
            if is_track(&s) {
                return Ok(s);
            }
        }
        Err(windows::core::Error::empty())
    }

    fn is_track(s: &Session) -> bool {
        let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
        let dur = s
            .GetTimelineProperties()
            .ok()
            .map(|tl| {
                let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                (end - start) / 10_000
            })
            .unwrap_or(0);
        let title = s.TryGetMediaPropertiesAsync().ok().and_then(|op| op.join().ok()).and_then(|p| p.Title().ok()).map(|h| h.to_string()).unwrap_or_default();
        looks_like_track(&app, &title, dur)
    }

    pub fn read(m: &Manager) -> windows::core::Result<MediaState> {
        let s = match pick(m) {
            Ok(s) => s,
            Err(_) => return Ok(MediaState::default()),
        };
        let props = s.TryGetMediaPropertiesAsync()?.join()?;
        let info = s.GetPlaybackInfo()?;
        let tl = s.GetTimelineProperties()?;
        let title = props.Title()?.to_string();
        let artist = props.Artist()?.to_string();
        let album = props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
        let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
        let playing = info.PlaybackStatus()? == Status::Playing;
        let pos = tl.Position()?.Duration / 10_000;
        let end = tl.EndTime()?.Duration / 10_000;
        let start = tl.StartTime().map(|t| t.Duration / 10_000).unwrap_or(0);
        let updated = tl.LastUpdatedTime()?.UniversalTime;
        let updated_ms = if updated > EPOCH_DIFF_100NS { (updated - EPOCH_DIFF_100NS) / 10_000 } else { now_ms() };
        // Некоторые плееры не обновляют время замера: не даём позиции «убегать».
        let updated_ms = if now_ms() - updated_ms > 6 * 3600 * 1000 { now_ms() } else { updated_ms };
        Ok(MediaState {
            available: !title.is_empty(),
            track_key: format!("{app}|{artist}|{title}"),
            app,
            title,
            artist,
            album,
            playing,
            position_ms: (pos - start).max(0),
            duration_ms: (end - start).max(0),
            updated_at: updated_ms,
            cover: None,
        })
    }

    pub fn cover(m: &Manager) -> windows::core::Result<Option<String>> {
        use base64::Engine;
        let s = pick(m)?;
        let props = s.TryGetMediaPropertiesAsync()?.join()?;
        let Ok(thumb) = props.Thumbnail() else { return Ok(None) };
        let stream = thumb.OpenReadAsync()?.join()?;
        let size = stream.Size()? as u32;
        if size == 0 || size > 8 * 1024 * 1024 {
            return Ok(None);
        }
        let ctype = stream.ContentType().map(|c| c.to_string()).unwrap_or_default();
        let reader = DataReader::CreateDataReader(&stream)?;
        let op: IAsyncOperation<u32> = reader.LoadAsync(size)?.cast()?;
        let n = op.join()?;
        let mut buf = vec![0u8; n as usize];
        reader.ReadBytes(&mut buf)?;
        let mime = if ctype.starts_with("image/") { ctype } else { "image/png".into() };
        Ok(Some(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&buf)
        )))
    }

    pub fn control(m: &Manager, cmd: MediaCmd) -> windows::core::Result<()> {
        let s = pick(m)?;
        let op = match cmd {
            MediaCmd::Toggle => s.TryTogglePlayPauseAsync()?,
            MediaCmd::Play => s.TryPlayAsync()?,
            MediaCmd::Pause => s.TryPauseAsync()?,
            MediaCmd::Next => s.TrySkipNextAsync()?,
            MediaCmd::Prev => s.TrySkipPreviousAsync()?,
            MediaCmd::Seek(ms) => {
                let start = s.GetTimelineProperties()?.StartTime().map(|t| t.Duration).unwrap_or(0);
                s.TryChangePlaybackPositionAsync(start + ms * 10_000)?
            }
        };
        let _ = op.join();
        Ok(())
    }
}

#[cfg(not(windows))]
fn worker(_app: AppHandle, rx: Receiver<MediaCmd>, _shared: std::sync::Arc<parking_lot::Mutex<MediaState>>) {
    // На других ОС медиасеанса нет: просто принимаем команды, чтобы канал не закрылся.
    while rx.recv().is_ok() {}
}

#[cfg(test)]
mod track_tests {
    use super::looks_like_track;
    #[test]
    fn messenger_voice_is_not_a_track() {
        assert!(!looks_like_track("TelegramDesktop", "сегодня в 18:14", 0));
        assert!(!looks_like_track("Unknown.App", "сегодня в 18:14", 0));
        assert!(!looks_like_track("TelegramDesktop", "Мама", 0));
        assert!(looks_like_track("Spotify.exe", "8 миля", 115_000));
        assert!(looks_like_track("Spotify.exe", "8 миля", 0));
        assert!(looks_like_track("Some.Player", "8 миля", 115_000));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differs_ignores_normal_progress() {
        let a = MediaState { available: true, playing: true, position_ms: 1000, updated_at: 10_000, ..Default::default() };
        let b = MediaState { position_ms: 3000, updated_at: 12_000, ..a.clone() };
        assert!(!differs(&a, &b));
        let c = MediaState { position_ms: 60_000, updated_at: 12_000, ..a.clone() };
        assert!(differs(&a, &c));
    }
}
