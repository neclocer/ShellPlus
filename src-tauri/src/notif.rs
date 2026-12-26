use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u64,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub at: i64,
    #[serde(default)]
    pub read: bool,
}

const MAX: usize = 150;
static NOTES: Mutex<Option<Vec<Note>>> = Mutex::new(None);

fn path() -> std::path::PathBuf {
    crate::config::data_dir().join("notifications.json")
}

fn with<T>(f: impl FnOnce(&mut Vec<Note>) -> T) -> T {
    let mut g = NOTES.lock();
    if g.is_none() {
        *g = Some(std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default());
    }
    f(g.as_mut().unwrap())
}

fn save(v: &[Note]) {
    let _ = crate::config::write_atomic(&path(), &serde_json::to_string(v).unwrap_or_default());
}

pub fn push(list: &mut Vec<Note>, mut n: Note) -> Note {
    if let Some(last) = list.first() {
        if last.title == n.title && last.body == n.body && n.at - last.at < 3000 {
            return last.clone();
        }
    }
    n.id = list.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    list.insert(0, n.clone());
    list.truncate(MAX);
    n
}

#[tauri::command]
pub async fn notif_add(app: AppHandle, kind: String, title: String, body: Option<String>, icon: Option<String>) {
    if kind == "track" {
        return;
    }
    let n = Note { id: 0, kind, title, body: body.unwrap_or_default(), icon, at: crate::media::now_ms(), read: false };
    let added = with(|v| {
        let a = push(v, n);
        save(v);
        a
    });
    let _ = app.emit("notif://added", added);
}

#[tauri::command]
pub async fn notif_list() -> Vec<Note> {
    with(|v| v.clone())
}

#[tauri::command]
pub async fn notif_clear(app: AppHandle) {
    with(|v| {
        v.clear();
        save(v);
    });
    let _ = app.emit("notif://cleared", ());
}

#[tauri::command]
pub async fn notif_remove(id: u64) {
    with(|v| {
        v.retain(|x| x.id != id);
        save(v);
    });
}

#[tauri::command]
pub async fn notif_read_all(app: AppHandle) {
    with(|v| {
        v.iter_mut().for_each(|x| x.read = true);
        save(v);
    });
    let _ = app.emit("notif://read", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(t: &str, at: i64) -> Note {
        Note { id: 0, kind: "x".into(), title: t.into(), body: String::new(), icon: None, at, read: false }
    }

    #[test]
    fn push_dedups_and_caps() {
        let mut v = vec![];
        push(&mut v, n("a", 0));
        push(&mut v, n("a", 1000));
        assert_eq!(v.len(), 1);
        push(&mut v, n("a", 10_000));
        assert_eq!(v.len(), 2);
        for i in 0..400 {
            push(&mut v, n(&format!("t{i}"), 20_000 + i));
        }
        assert_eq!(v.len(), MAX);
        assert_eq!(v[0].title, "t399");
        assert!(v[0].id > v[1].id);
    }
}
