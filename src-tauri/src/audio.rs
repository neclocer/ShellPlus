use std::sync::atomic::{AtomicU8, Ordering};
use tauri::AppHandle;

pub const WALLPAPER: u8 = 1;
pub const ISLAND: u8 = 2;
pub const WIDGETS: u8 = 4;
pub const BANDS: usize = 32;
pub const FFT_SIZE: usize = 1024;

static CONSUMERS: AtomicU8 = AtomicU8::new(0);
static RUNNING: AtomicU8 = AtomicU8::new(0);

pub fn set_active(app: &AppHandle, on: bool) {
    set_consumer(app, WALLPAPER, on);
}

pub fn set_consumer(app: &AppHandle, who: u8, on: bool) {
    if on {
        CONSUMERS.fetch_or(who, Ordering::SeqCst);
    } else {
        CONSUMERS.fetch_and(!who, Ordering::SeqCst);
    }
    if CONSUMERS.load(Ordering::SeqCst) != 0 && RUNNING.swap(1, Ordering::SeqCst) == 0 {
        let app = app.clone();
        std::thread::Builder::new()
            .name("audio-level".into())
            .spawn(move || {
                #[cfg(windows)]
                let ok = match imp::run(&app) {
                    Ok(()) => true,
                    Err(e) => {
                        tracing::warn!("захват звука недоступен: {e}");
                        false
                    }
                };
                #[cfg(not(windows))]
                let ok = false;
                RUNNING.store(0, Ordering::SeqCst);
                if ok && CONSUMERS.load(Ordering::SeqCst) != 0 {
                    set_consumer(&app, 0, true);
                }
            })
            .ok();
    }
}

pub fn consumers() -> u8 {
    CONSUMERS.load(Ordering::SeqCst)
}

#[tauri::command]
pub async fn audio_listen(app: AppHandle, who: String, on: bool) {
    let bit = match who.as_str() {
        "island" => ISLAND,
        "widgets" => WIDGETS,
        "wallpaper" => WALLPAPER,
        _ => return,
    };
    set_consumer(&app, bit, on);
}

pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n < 2 || !n.is_power_of_two() || im.len() != n {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut i = 0;
        while i < n {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (i + k, i + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
            i += len;
        }
        len <<= 1;
    }
}

pub fn band_edges(rate: f32, bands: usize, size: usize) -> Vec<(usize, usize)> {
    let (lo, hi) = (40.0f32, (rate / 2.0).min(16_000.0));
    let bin_hz = rate / size as f32;
    let mut out = Vec::with_capacity(bands);
    let mut prev_end = 1usize;
    for b in 0..bands {
        let f0 = lo * (hi / lo).powf(b as f32 / bands as f32);
        let f1 = lo * (hi / lo).powf((b + 1) as f32 / bands as f32);
        let s = ((f0 / bin_hz).floor() as usize).max(prev_end.min(size / 2 - 1)).max(1);
        let e = ((f1 / bin_hz).ceil() as usize).max(s + 1).min(size / 2);
        prev_end = e;
        out.push((s, e));
    }
    out
}

pub fn spectrum(samples: &[f32], rate: f32, bands: usize) -> Vec<f32> {
    let n = FFT_SIZE.min(samples.len().next_power_of_two());
    if n < 64 || samples.len() < n {
        return vec![0.0; bands];
    }
    let src = &samples[samples.len() - n..];
    let mut re: Vec<f32> = src
        .iter()
        .enumerate()
        .map(|(i, s)| s * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos()))
        .collect();
    let mut im = vec![0.0f32; n];
    fft(&mut re, &mut im);
    band_edges(rate, bands, n)
        .into_iter()
        .map(|(s, e)| {
            let mut peak = 0f32;
            for k in s..e {
                peak = peak.max((re[k] * re[k] + im[k] * im[k]).sqrt());
            }
            let mag = peak / (n as f32 / 4.0);
            let db = 20.0 * mag.max(1e-6).log10();
            ((db + 60.0) / 60.0).clamp(0.0, 1.0)
        })
        .collect()
}

pub struct Smoother {
    pub bands: Vec<f32>,
}

impl Smoother {
    pub fn new(n: usize) -> Self {
        Smoother { bands: vec![0.0; n] }
    }
    pub fn push(&mut self, target: &[f32]) -> &[f32] {
        for (b, t) in self.bands.iter_mut().zip(target) {
            *b = if *t > *b { *b + (*t - *b) * 0.6 } else { *b * 0.82 + *t * 0.18 };
        }
        &self.bands
    }
}

#[cfg(windows)]
mod imp {
    use super::{Smoother, BANDS, CONSUMERS, FFT_SIZE, WALLPAPER};
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use tauri::{AppHandle, Emitter};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    pub fn run(app: &AppHandle) -> windows::core::Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let channels = (*fmt).nChannels.max(1) as usize;
            let bits = (*fmt).wBitsPerSample;
            let rate = (*fmt).nSamplesPerSec as f32;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None)?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            tracing::info!("звук: слушаю системный вывод ({channels} кан., {bits} бит, {rate} Гц)");
            let (mut level, mut bass, mut lp) = (0f32, 0f32, 0f32);
            let mut ring: Vec<f32> = vec![0.0; FFT_SIZE * 2];
            let mut smooth = Smoother::new(BANDS);
            let mut quiet_frames = 0u32;
            while CONSUMERS.load(Ordering::SeqCst) != 0 {
                std::thread::sleep(Duration::from_millis(33));
                let (mut sum, mut sum_lp, mut count) = (0f32, 0f32, 0usize);
                let mut packet = cap.GetNextPacketSize()?;
                while packet > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    if !silent && !data.is_null() && (bits == 32 || bits == 16) {
                        let total = frames as usize * channels;
                        let mono: Vec<f32> = if bits == 32 {
                            let s = std::slice::from_raw_parts(data as *const f32, total);
                            s.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect()
                        } else {
                            let s = std::slice::from_raw_parts(data as *const i16, total);
                            s.chunks(channels).map(|f| f.iter().map(|x| *x as f32 / 32768.0).sum::<f32>() / channels as f32).collect()
                        };
                        for m in mono {
                            lp += (m - lp) * 0.02;
                            sum += m * m;
                            sum_lp += lp * lp;
                            count += 1;
                            ring.push(m);
                        }
                        if ring.len() > FFT_SIZE * 4 {
                            ring.drain(..ring.len() - FFT_SIZE * 2);
                        }
                    }
                    cap.ReleaseBuffer(frames)?;
                    packet = cap.GetNextPacketSize()?;
                }
                let (rms, rms_lp) = if count > 0 { ((sum / count as f32).sqrt(), (sum_lp / count as f32).sqrt()) } else { (0.0, 0.0) };
                let target = (rms * 4.0).min(1.0);
                let target_b = (rms_lp * 8.0).min(1.0);
                level = if target > level { target } else { level * 0.85 + target * 0.15 };
                bass = if target_b > bass { target_b } else { bass * 0.8 + target_b * 0.2 };
                let who = CONSUMERS.load(Ordering::SeqCst);
                if who & WALLPAPER != 0 {
                    let _ = app.emit_to("wallpaper", "audio://level", serde_json::json!({ "level": level, "bass": bass }));
                }
                if count == 0 {
                    for _ in 0..(rate as usize / 30) {
                        ring.push(0.0);
                    }
                    if ring.len() > FFT_SIZE * 4 {
                        ring.drain(..ring.len() - FFT_SIZE * 2);
                    }
                }
                let raw = super::spectrum(&ring, rate, BANDS);
                let bands = smooth.push(&raw).to_vec();
                let loud = bands.iter().any(|b| *b > 0.02);
                quiet_frames = if loud { 0 } else { quiet_frames.saturating_add(1) };
                if quiet_frames < 20 {
                    let payload = serde_json::json!({ "bands": bands, "level": level, "bass": bass });
                    for label in ["island", "widgets", "wallpaper", "dock"] {
                        let _ = app.emit_to(label, "audio://spectrum", payload.clone());
                    }
                }
            }
            let _ = client.Stop();
            CoTaskMemFree(Some(fmt as *const _));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_sine() {
        let rate = 48_000.0;
        let f = 1000.0;
        let samples: Vec<f32> = (0..FFT_SIZE).map(|i| (2.0 * std::f32::consts::PI * f * i as f32 / rate).sin() * 0.5).collect();
        let b = spectrum(&samples, rate, BANDS);
        let edges = band_edges(rate, BANDS, FFT_SIZE);
        let bin = (f / (rate / FFT_SIZE as f32)).round() as usize;
        let want = edges.iter().position(|(s, e)| bin >= *s && bin < *e).unwrap();
        let max = b.iter().cloned().enumerate().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap().0;
        assert!((max as i32 - want as i32).abs() <= 1, "peak {max}, want {want}");
        assert!(b[max] > 0.7);
        assert!(b[0] < 0.4);
    }

    #[test]
    fn silence_is_zero() {
        let b = spectrum(&vec![0.0; FFT_SIZE], 44_100.0, BANDS);
        assert!(b.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn edges_monotonic() {
        let e = band_edges(44_100.0, BANDS, FFT_SIZE);
        assert_eq!(e.len(), BANDS);
        for w in e.windows(2) {
            assert!(w[0].1 <= w[1].1);
            assert!(w[1].0 < w[1].1);
        }
        assert!(e.last().unwrap().1 <= FFT_SIZE / 2);
    }
}
