#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::System::Performance::*;

    pub struct Gpu {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
    }

    unsafe impl Send for Gpu {}

    impl Gpu {
        pub fn new() -> Option<Gpu> {
            unsafe {
                let mut query = PDH_HQUERY::default();
                if PdhOpenQueryW(None, 0, &mut query) != 0 {
                    return None;
                }
                let mut counter = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(query, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut counter) != 0 {
                    let _ = PdhCloseQuery(query);
                    return None;
                }
                let _ = PdhCollectQueryData(query);
                Some(Gpu { query, counter })
            }
        }

        pub fn sample(&mut self) -> Option<f32> {
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return None;
                }
                let mut size = 0u32;
                let mut count = 0u32;
                let _ = PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
                if size == 0 {
                    return Some(0.0);
                }
                let mut buf = vec![0u8; size as usize + 16];
                let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                    return None;
                }
                let slice = std::slice::from_raw_parts(items, count as usize);
                let total: f64 = slice.iter().map(|it| it.FmtValue.Anonymous.doubleValue).filter(|v| v.is_finite() && *v >= 0.0).sum();
                Some(total.min(100.0) as f32)
            }
        }
    }

    impl Drop for Gpu {
        fn drop(&mut self) {
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Gpu;
    impl Gpu {
        pub fn new() -> Option<Gpu> {
            None
        }
        pub fn sample(&mut self) -> Option<f32> {
            None
        }
    }
}

pub use imp::Gpu;
