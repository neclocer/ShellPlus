# Contributing to ShellPlus

Thanks for wanting to help. Issues and pull requests can be written in English or Russian.

## Reporting a bug

Please include:

- your Windows version and build (`winver`), and the number of monitors;
- what you did, what you expected and what happened;
- the newest log from `%LOCALAPPDATA%\ShellPlus\logs` (it contains no passwords, but check it for paths you'd rather not share);
- a screenshot or a short video if it's something visual.

## Development setup

See [Build from source](README.md#build-from-source). In short:

```sh
npm install
npm run tauri dev
```

For UI-only work you don't need Windows: `npm run dev` and open `http://localhost:5173/?w=settings`
(other windows: `island`, `wheel`, `editor`, `lyrics`, `dock`). It runs with demo data.

## Project layout

| Path | What |
|---|---|
| `src-tauri/src/` | Rust backend: windows and hit-testing (`windows_mgr.rs`), desktop and taskbar (`desktop.rs`, `winutil.rs`), music (`media.rs`), lyrics and weather (`net.rs`), SSH/SFTP (`ssh.rs`), wallpapers (`wallpaper.rs`, `we.rs`, `audio.rs`), radial menus (`wheels.rs`, `actions.rs`), config (`config.rs`). |
| `src/windows/` | One React entry per window: island, wheel, editor, settings, dock, widgets, wallpaper, explorer, terminal and more. |
| `src/components/`, `src/lib/` | Shared UI pieces, IPC wrappers, store, themes. |
| `docs/DEVLOG.md` | Development log with decisions and what was tried (in Russian). |

## Pull requests

1. Keep a PR to one change, and describe the problem it solves.
2. Before pushing, run:
   ```sh
   npm run typecheck
   cd src-tauri && cargo test --lib && cargo clippy
   ```
3. Format Rust with `cargo fmt`.
4. Anything that touches Windows itself (the taskbar, the desktop, the registry, Explorer) must restore the user's
   previous state on exit and after a crash, and must log what it changed.
5. Never store secrets in config files or logs. Passwords go to the Windows Credential Manager (`secrets.rs`).
6. UI text is Russian for now. If you add strings, keep them short and plain.

## Code style

- Small functions with a comment where the *why* isn't obvious, especially for Windows quirks.
- Prefer logging over silent failure: a user's log is often the only way to debug their machine.
- No new dependencies without a reason in the PR description.
