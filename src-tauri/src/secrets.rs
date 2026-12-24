//! Пароли и фразы ключей — в Диспетчере учётных данных Windows.
//! В конфиге хранится только имя записи (`ShellPlus:server:<id>`).

pub fn target(id: &str) -> String {
    format!("ShellPlus:server:{id}")
}

#[cfg(windows)]
mod imp {
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    pub fn set(target: &str, user: &str, secret: &str) -> Result<(), String> {
        let t = HSTRING::from(target);
        let u = HSTRING::from(user);
        let blob: Vec<u8> = secret.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(t.as_ptr() as *mut _),
            UserName: PWSTR(u.as_ptr() as *mut _),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut _,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&cred, 0) }.map_err(|e| format!("Не удалось сохранить пароль: {e}"))
    }

    pub fn get(target: &str) -> Option<String> {
        let t = HSTRING::from(target);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            CredReadW(PCWSTR(t.as_ptr()), CRED_TYPE_GENERIC, None, &mut p).ok()?;
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let s = String::from_utf16_lossy(&units);
            CredFree(p as *const _);
            Some(s)
        }
    }

    pub fn delete(target: &str) {
        let t = HSTRING::from(target);
        unsafe {
            let _ = CredDeleteW(PCWSTR(t.as_ptr()), CRED_TYPE_GENERIC, None);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    // Для разработки на других ОС: только в памяти процесса.
    use std::collections::HashMap;
    use std::sync::Mutex;
    static STORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub fn set(target: &str, _user: &str, secret: &str) -> Result<(), String> {
        STORE.lock().unwrap().get_or_insert_with(HashMap::new).insert(target.into(), secret.into());
        Ok(())
    }
    pub fn get(target: &str) -> Option<String> {
        STORE.lock().unwrap().as_ref()?.get(target).cloned()
    }
    pub fn delete(target: &str) {
        if let Some(m) = STORE.lock().unwrap().as_mut() {
            m.remove(target);
        }
    }
}

pub use imp::{delete, get, set};
