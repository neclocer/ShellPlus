//! Команды окон для серверов: терминал, файлы, пароли.

use crate::{secrets, ssh, AppState};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

type R<T> = Result<T, String>;

#[tauri::command]
pub async fn server_set_secret(id: String, user: String, secret: String) -> R<()> {
    if secret.is_empty() {
        secrets::delete(&secrets::target(&id));
        return Ok(());
    }
    secrets::set(&secrets::target(&id), &user, &secret)
}

#[tauri::command]
pub async fn server_has_secret(id: String) -> bool {
    secrets::get(&secrets::target(&id)).is_some()
}

#[tauri::command]
pub async fn server_delete_secret(id: String) {
    secrets::delete(&secrets::target(&id));
}

#[tauri::command]
pub async fn server_test(app: AppHandle, id: String) -> R<String> {
    let s = ssh::find_server(&app, &id)?;
    let (_, out) = ssh::exec(&app, &s, "uname -srm; uptime -p 2>/dev/null || uptime").await?;
    Ok(out.trim().to_string())
}

#[tauri::command]
pub async fn server_trust(app: AppHandle, id: String, fingerprint: String) -> R<()> {
    let s = ssh::find_server(&app, &id)?;
    ssh::trust(&s, &fingerprint)
}

#[tauri::command]
pub async fn ssh_exec(app: AppHandle, id: String, command: String) -> R<Value> {
    let s = ssh::find_server(&app, &id)?;
    let (code, out) = ssh::exec(&app, &s, &command).await?;
    Ok(json!({"code": code, "out": out}))
}

#[tauri::command]
pub async fn term_open(app: AppHandle, server: String, cols: u32, rows: u32, command: Option<String>) -> R<String> {
    ssh::term_open(&app, &server, cols, rows, command).await
}

#[tauri::command]
pub async fn term_write(app: AppHandle, id: String, data: String) -> R<()> {
    ssh::term_send(&app, &id, ssh::TermCmd::Data(data.into_bytes()))
}

#[tauri::command]
pub async fn term_resize(app: AppHandle, id: String, cols: u32, rows: u32) -> R<()> {
    ssh::term_send(&app, &id, ssh::TermCmd::Resize(cols, rows))
}

#[tauri::command]
pub async fn term_close(app: AppHandle, id: String) {
    let _ = ssh::term_send(&app, &id, ssh::TermCmd::Close);
}

#[tauri::command]
pub async fn sftp_list(app: AppHandle, server: String, path: String) -> R<Value> {
    ssh::sftp_list(&app, &server, &path).await
}

#[tauri::command]
pub async fn sftp_op(app: AppHandle, server: String, op: String, a: String, b: Option<String>) -> R<()> {
    if op == "rmrf" {
        return ssh::sftp_rm_rf(&app, &server, &a).await;
    }
    ssh::sftp_op(&app, &server, &op, &a, b.as_deref().unwrap_or("")).await
}

#[tauri::command]
pub async fn sftp_download(app: AppHandle, server: String, remote: String, local_dir: String, id: String) -> R<String> {
    ssh::download(&app, &server, &remote, &local_dir, &id).await
}

#[tauri::command]
pub async fn sftp_upload(app: AppHandle, server: String, local: String, remote_dir: String, id: String) -> R<String> {
    ssh::upload(&app, &server, &local, &remote_dir, &id).await
}

#[tauri::command]
pub async fn sftp_edit(app: AppHandle, server: String, remote: String) -> R<String> {
    ssh::edit(&app, &server, &remote).await
}

#[tauri::command]
pub async fn local_list(path: String) -> R<Value> {
    ssh::local_list(&path)
}

#[tauri::command]
pub async fn local_op(op: String, a: String, b: Option<String>) -> R<()> {
    let r = match op.as_str() {
        "mkdir" => std::fs::create_dir_all(&a),
        "rm" => {
            let p = std::path::Path::new(&a);
            if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
        }
        "rename" => std::fs::rename(&a, b.unwrap_or_default()),
        "open" => return crate::system::imp::shell_execute(&a, "", "open", "", true),
        _ => return Err("Неизвестная операция".into()),
    };
    r.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn server_status(app: AppHandle, id: String) -> R<Value> {
    ssh::status(&app, &id).await
}

/// Сбросить соединения (например, после смены пароля).
#[tauri::command]
pub async fn servers_reset(app: AppHandle) -> R<()> {
    app.state::<AppState>().ext.ssh.reset().await;
    Ok(())
}
