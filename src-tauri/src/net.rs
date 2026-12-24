//! Сеть: текст песен (LRCLIB) и погода (Open-Meteo). Оба сервиса без ключей.

use crate::config::data_dir;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::hash::{Hash, Hasher};
use std::time::Duration;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("ShellPlus/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()
        .expect("http client")
}

// ---------------- Тексты песен ----------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricLine {
    pub t: i64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Lyrics {
    pub synced: Vec<LyricLine>,
    pub plain: Option<String>,
    pub found: bool,
    /// Когда записано в кэш (unix, с) — пустой результат перепроверяем через 3 дня.
    pub cached_at: i64,
}

/// Разбирает LRC: строки вида `[01:23.45] текст`, допускает несколько меток на строке.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut out = vec![];
    for line in text.lines() {
        let mut rest = line.trim();
        let mut stamps = vec![];
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            if let Some(ms) = parse_stamp(tag) {
                stamps.push(ms);
            }
            rest = stripped[end + 1..].trim_start();
        }
        for t in stamps {
            out.push(LyricLine { t, text: rest.trim().to_string() });
        }
    }
    out.sort_by_key(|l| l.t);
    out
}

fn parse_stamp(tag: &str) -> Option<i64> {
    let (m, s) = tag.split_once(':')?;
    let m: i64 = m.trim().parse().ok()?;
    let s: f64 = s.trim().replace(',', ".").parse().ok()?;
    Some(m * 60_000 + (s * 1000.0).round() as i64)
}

fn cache_path(key: &str) -> std::path::PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.to_lowercase().hash(&mut h);
    data_dir().join("lyrics").join(format!("{:016x}.json", h.finish()))
}

fn unix_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn lyrics_from_json(v: &Value) -> Lyrics {
    let synced = v.get("syncedLyrics").and_then(|s| s.as_str()).map(parse_lrc).unwrap_or_default();
    let plain = v.get("plainLyrics").and_then(|s| s.as_str()).map(|s| s.to_string()).filter(|s| !s.trim().is_empty());
    Lyrics { found: !synced.is_empty() || plain.is_some(), synced, plain, cached_at: unix_s() }
}

/// Убирает из названия «(Remastered 2011)», «- Live» и т.п., чтобы лучше находилось.
fn clean_title(t: &str) -> String {
    let mut s = t.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let (Some(a), Some(b)) = (s.find(open), s.rfind(close)) {
            if a < b {
                let inner = s[a + 1..b].to_lowercase();
                if ["remaster", "live", "version", "edit", "mix", "feat", "ft."].iter().any(|w| inner.contains(w)) {
                    s.replace_range(a..=b, "");
                    continue;
                }
            }
            break;
        }
    }
    s.trim().to_string()
}

/// GET с повтором: при сетевой ошибке ещё две попытки с паузой. Ok(None) — сервер ответил «нет».
async fn get_json(c: &reqwest::Client, url: &str, q: &[(&str, String)], net_err: &mut bool) -> Option<Value> {
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(1500 * attempt)).await;
        }
        match c.get(url).query(q).send().await {
            Ok(r) if r.status().is_success() => return r.json::<Value>().await.ok(),
            Ok(r) if r.status().as_u16() == 404 => return None,
            Ok(r) if r.status().is_server_error() || r.status().as_u16() == 429 => continue,
            Ok(_) => return None,
            Err(e) => {
                tracing::debug!("LRCLIB: {e}");
                continue;
            }
        }
    }
    *net_err = true;
    None
}

pub async fn lyrics(title: &str, artist: &str, album: &str, duration_ms: i64) -> Result<Lyrics, String> {
    // Без исполнителя это обычно заголовок вкладки браузера, а не песня — не ищем.
    if artist.trim().is_empty() {
        return Ok(Lyrics { cached_at: unix_s(), ..Default::default() });
    }
    let key = format!("{artist}|{title}|{}", duration_ms / 2000);
    let path = cache_path(&key);
    if let Ok(text) = tokio::fs::read_to_string(&path).await {
        if let Ok(l) = serde_json::from_str::<Lyrics>(&text) {
            // «Не найдено» помним только 6 часов: текст могли добавить на LRCLIB.
            if l.found || unix_s() - l.cached_at < 6 * 3600 {
                return Ok(l);
            }
        }
    }
    let c = client();
    let title_c = clean_title(title);
    let dur = (duration_ms as f64 / 1000.0).round() as i64;
    let mut result = Lyrics { cached_at: unix_s(), ..Default::default() };

    let mut net_err = false;
    // 1) точный запрос по названию, исполнителю, альбому и длительности
    let mut q: Vec<(&str, String)> = vec![("track_name", title_c.clone()), ("artist_name", artist.to_string())];
    if !album.is_empty() {
        q.push(("album_name", album.to_string()));
    }
    if dur > 0 {
        q.push(("duration", dur.to_string()));
    }
    if let Some(v) = get_json(&c, "https://lrclib.net/api/get", &q, &mut net_err).await {
        result = lyrics_from_json(&v);
    }
    let has = |v: &Value, k: &str| v.get(k).and_then(|s| s.as_str()).is_some_and(|s| !s.trim().is_empty());
    // 2) поиск, берём ближайший по длительности, синхронный в приоритете
    if !result.found {
        let q = [("track_name", title_c.clone()), ("artist_name", artist.to_string())];
        if let Some(Value::Array(arr)) = get_json(&c, "https://lrclib.net/api/search", &q, &mut net_err).await {
            let best = arr
                .iter()
                .filter(|v| has(v, "syncedLyrics") || has(v, "plainLyrics"))
                .min_by_key(|v| {
                    let d = v.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0) as i64;
                    (if dur > 0 { (d - dur).abs() } else { 0 }) + if has(v, "syncedLyrics") { 0 } else { 5 }
                });
            if let Some(v) = best {
                let d = v.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0) as i64;
                if dur == 0 || (d - dur).abs() <= 8 {
                    result = lyrics_from_json(v);
                }
            }
        }
    }
    // 3) общий поиск «исполнитель название»: помогает, когда плеер пишет нескольких
    //    исполнителей через запятую или добавляет лишнее к названию.
    if !result.found {
        let main_artist = artist.split([',', '&', ';']).next().unwrap_or(artist).trim().to_string();
        let title_short = title_c.split(" - ").next().unwrap_or(&title_c).trim().to_string();
        for qs in [format!("{main_artist} {title_short}"), title_short.clone()] {
            let Some(Value::Array(arr)) = get_json(&c, "https://lrclib.net/api/search", &[("q", qs)], &mut net_err).await else { continue };
            let best = arr
                .iter()
                .filter(|v| has(v, "syncedLyrics") || has(v, "plainLyrics"))
                .filter(|v| {
                    let d = v.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0) as i64;
                    dur == 0 || (d - dur).abs() <= 3
                })
                .min_by_key(|v| if has(v, "syncedLyrics") { 0 } else { 1 });
            if let Some(v) = best {
                result = lyrics_from_json(v);
                break;
            }
        }
    }
    // Сетевая ошибка — это не «текста нет»: не запоминаем, в следующий раз спросим снова.
    if !result.found && net_err {
        return Err("LRCLIB не отвечает".into());
    }
    // Пока плеер не сообщил длительность, «не найдено» не запоминаем.
    if !result.found && dur == 0 {
        return Ok(result);
    }
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    if let Ok(text) = serde_json::to_string(&result) {
        let _ = tokio::fs::write(&path, text).await;
    }
    Ok(result)
}

// ---------------- Погода ----------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Weather {
    pub city: String,
    pub temp: f64,
    pub feels: f64,
    pub code: i64,
    pub is_day: bool,
    pub wind: f64,
    pub wind_dir: f64,
    pub humidity: f64,
    pub pressure: f64,
    pub hourly: Vec<HourPoint>,
    pub daily: Vec<DayPoint>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HourPoint {
    pub time: String,
    pub temp: f64,
    pub code: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayPoint {
    pub date: String,
    pub min: f64,
    pub max: f64,
    pub code: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub country: String,
    pub admin: String,
    pub lat: f64,
    pub lon: f64,
}

pub async fn weather(lat: f64, lon: f64, city: &str, fahrenheit: bool) -> Result<Weather, String> {
    let mut q = vec![
        ("latitude", lat.to_string()),
        ("longitude", lon.to_string()),
        (
            "current",
            "temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,wind_direction_10m,relative_humidity_2m,surface_pressure".into(),
        ),
        ("hourly", "temperature_2m,weather_code".into()),
        ("daily", "temperature_2m_max,temperature_2m_min,weather_code".into()),
        ("forecast_days", "5".into()),
        ("timezone", "auto".into()),
        ("wind_speed_unit", "ms".into()),
    ];
    if fahrenheit {
        q.push(("temperature_unit", "fahrenheit".into()));
    }
    let v: Value = client()
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&q)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_weather(&v, city))
}

pub fn parse_weather(v: &Value, city: &str) -> Weather {
    let cur = &v["current"];
    let f = |x: &Value| x.as_f64().unwrap_or(0.0);
    let now_time = cur["time"].as_str().unwrap_or("").to_string();
    let mut hourly = vec![];
    if let (Some(times), Some(temps), Some(codes)) =
        (v["hourly"]["time"].as_array(), v["hourly"]["temperature_2m"].as_array(), v["hourly"]["weather_code"].as_array())
    {
        // Начинаем с текущего часа.
        let hour_prefix = now_time.get(..13).unwrap_or("");
        let start = times.iter().position(|t| t.as_str().map(|s| s.starts_with(hour_prefix)).unwrap_or(false)).unwrap_or(0);
        for i in start..(start + 24).min(times.len()) {
            hourly.push(HourPoint {
                time: times[i].as_str().unwrap_or("").get(11..16).unwrap_or("").to_string(),
                temp: f(&temps[i]),
                code: codes[i].as_i64().unwrap_or(0),
            });
        }
    }
    let mut daily = vec![];
    if let (Some(d), Some(mx), Some(mn), Some(c)) = (
        v["daily"]["time"].as_array(),
        v["daily"]["temperature_2m_max"].as_array(),
        v["daily"]["temperature_2m_min"].as_array(),
        v["daily"]["weather_code"].as_array(),
    ) {
        for i in 0..d.len().min(mx.len()).min(mn.len()).min(c.len()) {
            daily.push(DayPoint {
                date: d[i].as_str().unwrap_or("").to_string(),
                max: f(&mx[i]),
                min: f(&mn[i]),
                code: c[i].as_i64().unwrap_or(0),
            });
        }
    }
    Weather {
        city: city.to_string(),
        temp: f(&cur["temperature_2m"]),
        feels: f(&cur["apparent_temperature"]),
        code: cur["weather_code"].as_i64().unwrap_or(0),
        is_day: cur["is_day"].as_i64().unwrap_or(1) == 1,
        wind: f(&cur["wind_speed_10m"]),
        wind_dir: f(&cur["wind_direction_10m"]),
        humidity: f(&cur["relative_humidity_2m"]),
        // гПа → мм рт. ст.
        pressure: (f(&cur["surface_pressure"]) * 0.750_062).round(),
        hourly,
        daily,
        updated_at: unix_s(),
    }
}

pub async fn geo_search(query: &str) -> Result<Vec<Place>, String> {
    let v: Value = client()
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[("name", query), ("count", "8"), ("language", "ru"), ("format", "json")])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let mut out = vec![];
    for r in v["results"].as_array().cloned().unwrap_or_default() {
        out.push(Place {
            name: r["name"].as_str().unwrap_or("").into(),
            country: r["country"].as_str().unwrap_or("").into(),
            admin: r["admin1"].as_str().unwrap_or("").into(),
            lat: r["latitude"].as_f64().unwrap_or(0.0),
            lon: r["longitude"].as_f64().unwrap_or(0.0),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_parsing() {
        let l = parse_lrc("[00:01.50] Привет\n[ti:x]\n[00:03.00][00:10.00]Припев\n[01:00.00]");
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], LyricLine { t: 1500, text: "Привет".into() });
        assert_eq!(l[1].t, 3000);
        assert_eq!(l[2].text, "Припев");
        assert_eq!(l[3].t, 60_000);
    }

    #[test]
    fn title_cleanup() {
        assert_eq!(clean_title("Song (Remastered 2011)"), "Song");
        assert_eq!(clean_title("Song (Мой текст)"), "Song (Мой текст)");
    }

    #[test]
    fn weather_parsing() {
        let v = serde_json::json!({
            "current": {"time": "2026-12-23T22:00", "temperature_2m": 3.5, "weather_code": 61, "is_day": 0,
                         "wind_speed_10m": 5.0, "wind_direction_10m": 200, "relative_humidity_2m": 90, "surface_pressure": 1013},
            "hourly": {"time": ["2026-12-23T21:00", "2026-12-23T22:00", "2026-12-23T23:00"], "temperature_2m": [4, 3.5, 3], "weather_code": [3, 61, 61]},
            "daily": {"time": ["2026-12-23"], "temperature_2m_max": [5], "temperature_2m_min": [1], "weather_code": [61]}
        });
        let w = parse_weather(&v, "X");
        assert_eq!(w.hourly.len(), 2);
        assert_eq!(w.hourly[0].time, "22:00");
        assert_eq!(w.pressure, 760.0);
        assert!(!w.is_day);
    }
}
