//! Громкость того, что сейчас играет в Windows (захват WASAPI loopback), для обоев,
//! которые реагируют на музыку. Работает, только пока такие обои включены,
//! шлёт в окно обоев `audio://level` {level, bass} примерно 30 раз в секунду.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_active(app: &AppHandle, on: bool) {
    if on {
        if !ON.swap(true, Ordering::SeqCst) {
            let app = app.clone();
            std::thread::Builder::new()
                .name("audio-level".into())
                .spawn(move || {
                    #[cfg(windows)]
                    if let Err(e) = imp::run(&app) {
                        tracing::warn!("звук для обоев недоступен: {e}");
                    }
                    #[cfg(not(windows))]
                    let _ = &app;
                    ON.store(false, Ordering::SeqCst);
                })
                .ok();
        }
    } else {
        ON.store(false, Ordering::SeqCst);
    }
}

#[cfg(windows)]
mod imp {
    use super::ON;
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
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None)?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            tracing::info!("звук для обоев: слушаю системный вывод ({channels} кан., {bits} бит)");
            let (mut level, mut bass, mut lp) = (0f32, 0f32, 0f32);
            while ON.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(33));
                let (mut sum, mut sum_lp, mut count) = (0f32, 0f32, 0usize);
                let mut packet = cap.GetNextPacketSize()?;
                while packet > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    if !silent && !data.is_null() && bits == 32 {
                        // Общий формат микшера Windows почти всегда float32.
                        let s = std::slice::from_raw_parts(data as *const f32, frames as usize * channels);
                        for f in s.chunks(channels) {
                            let m = f.iter().sum::<f32>() / channels as f32;
                            lp += (m - lp) * 0.02; // ~150 Гц при 48 кГц
                            sum += m * m;
                            sum_lp += lp * lp;
                            count += 1;
                        }
                    }
                    cap.ReleaseBuffer(frames)?;
                    packet = cap.GetNextPacketSize()?;
                }
                let (rms, rms_lp) = if count > 0 { ((sum / count as f32).sqrt(), (sum_lp / count as f32).sqrt()) } else { (0.0, 0.0) };
                let target = (rms * 4.0).min(1.0);
                let target_b = (rms_lp * 8.0).min(1.0);
                // Быстро растёт, плавно спадает.
                level = if target > level { target } else { level * 0.85 + target * 0.15 };
                bass = if target_b > bass { target_b } else { bass * 0.8 + target_b * 0.2 };
                let _ = app.emit_to("wallpaper", "audio://level", serde_json::json!({ "level": level, "bass": bass }));
            }
            let _ = client.Stop();
            CoTaskMemFree(Some(fmt as *const _));
        }
        Ok(())
    }
}
