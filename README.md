<div align="center">

<img src="app-icon.png" width="96" alt="ShellPlus icon" />

# ShellPlus

**An animated shell add-on for Windows 10/11, written in Rust and React.**

A Dynamic Island–style bar, a radial launcher, a macOS-like dock, live wallpapers, SSH/SFTP and more,
layered on top of the normal Windows desktop. Nothing in Windows is replaced or patched.

[Русская версия](README.ru.md) · [Dev log](docs/DEVLOG.md) · [Contributing](CONTRIBUTING.md)

</div>

> [!WARNING]
> ShellPlus is an early version. It is used daily by its author, but expect rough edges, especially around
> the taskbar and wallpapers on some Windows builds. See [Known issues](#known-issues).

<!-- Screenshots: put PNGs into docs/screenshots/ and uncomment.
<p align="center">
  <img src="docs/screenshots/desktop.png" width="49%" alt="Desktop with dock, widgets and live wallpaper" />
  <img src="docs/screenshots/island.png" width="49%" alt="Island with music and lyrics" />
</p>
<p align="center">
  <img src="docs/screenshots/wheel.png" width="49%" alt="Radial menu" />
  <img src="docs/screenshots/settings.png" width="49%" alt="Settings" />
</p>
-->

## Features

| | |
|---|---|
| **Island** | A bar at the top of the screen with time, weather, music and timers. Expands on hover, with tabs for home, control center, music, weather, notifications, clipboard and servers. Gets out of the way over maximized windows and comes back with a click on the top edge. Glass, liquid glass and outline styles, seasonal decorations (garland, snow, petals, leaves). |
| **Control center** | Wi‑Fi and Bluetooth on/off, do not disturb, microphone mute, per-app volume, output device switch, brightness, sleep timer (pause music, sleep, shut down, lock), CPU/GPU/RAM, virtual desktops. |
| **Profiles** | Save wallpaper, theme, island, dock, widgets and music as one profile and switch in one click, by hotkey, from search, automatically when an app is open, or every day at a set time. Export and import `.shellprofile` files. |
| **Search** | Alt+Space opens a launcher: apps from Start and the Store, open windows, Windows settings, ShellPlus actions, profiles, SSH servers and snippets, clipboard history (`v text`), a calculator, paths, sites, web search and `> command`. |
| **Visualizer** | A real spectrum of the system sound (own FFT over WASAPI loopback) in 12 styles: in the collapsed island, as an island block, a widget and a live wallpaper. |
| **Notifications** | Every island card lands in a notification center with history. Notifications from other apps show on the island too, once ShellPlus registers its small sparse package and you allow access (Settings → Windows and files). Do not disturb keeps cards quiet and can mute Windows toasts too; a pomodoro turns it on by itself. |
| **Telegram** | New messages on the island and a Telegram tab with quick replies, through the official TDLib library and your own api_id/api_hash from my.telegram.org. Respects muted chats; can hide message text. Settings → Telegram. |
| **File wheel** | Start dragging a file from Explorer or the desktop and press Alt: a wheel appears. Drop the file on a sector to convert to JPG/PNG/WebP, compress, remove a plain background, square-crop, zip, copy, copy the path or see which program holds it. Everything runs locally; results go next to the original. |
| **Drag through** | While dragging from Explorer, press Shift and the Explorer window lets the mouse through, so you can drop into the window behind it. Off by default. |
| **Wheel volume** | Scroll over an app icon in the dock or on the Windows taskbar to change that app's volume; the island shows the level. |
| **Window places** | Remembers where each app's window was and how big, per monitor setup, and puts it back next time. Windows that end up off screen move to the center. Off by default. |
| **Flash monitor** | Lists windows and processes that appeared for a moment and vanished, and shows which program holds a file (Restart Manager), with an option to end it. |
| **Windows** | Layouts (halves, quarters, thirds, center, next monitor) as actions for the wheel, search and hot corners. Hot corners run any action. |
| **Music** | Works with any player that talks to Windows media controls (SMTC). Cover art, seeking, synced lyrics from [LRCLIB](https://lrclib.net) and a floating lyrics window. |
| **Radial menu** | Opens on a hotkey (Alt+Q by default). Launch apps and sites, send key combos, type text, run scripts or server commands, nest sub-menus. Built in a node-graph editor. |
| **Servers** | SSH terminal, two-pane SFTP file manager, remote file editing, ping and disk usage. Passwords live in Windows Credential Manager. |
| **Dock** | Pinned and running apps with magnification and live window previews on hover, a Start button that opens the launcher (right click for Windows Start), and a system area with language, network, volume and clock. Can hide the Windows taskbar and give it back on exit. |
| **Widgets** | Clock, weather, CPU/GPU/RAM, network, disks, calendar, countdown, world clock, photo, now playing, visualizer, note, servers, and your own text widgets with placeholders (time, weather, track, load, days until a date). |
| **Live wallpapers** | Video, image, GLSL shaders or your own web page, rendered behind the desktop icons. Pauses in games, when the desktop is covered and on battery. |
| **Wallpaper Engine import** | Experimental. Video and web wallpapers work as is; scene wallpapers are rebuilt with a subset of layers and effects. |
| **Explorer** | Its own file browser with tabs, quick places, thumbnails and search. Deleting only goes to the Recycle Bin. |
| **Extras** | Screenshots with markup and upload to your server, a color picker with a loupe, clipboard history, a memory readout in About, a desktop mascot (VRM model or built-in), themes (Glass, Graphite, Neon) with light and dark modes and an accent colour taken from the cover art. |

Every module can be switched on or off in Settings (tray icon → Settings).

## Install

1. Download the latest build from the Releases page *(coming soon)* or build it yourself (below).
2. Keep `shellplus.exe` and `WebView2Loader.dll` in the same folder and run `shellplus.exe`.
3. You need the **WebView2 Runtime**. It ships with Windows 11; on Windows 10 install
   "Microsoft Edge WebView2 Runtime (Evergreen)" from Microsoft.

The exe isn't code-signed yet, so SmartScreen may warn you: *More info → Run anyway*.

## Build from source

Requirements: [Rust](https://rustup.rs) (stable, MSVC toolchain on Windows), Visual Studio Build Tools with
"Desktop development with C++", [Node.js](https://nodejs.org) 20+, and WebView2.

```sh
npm install
npm run tauri dev      # development, UI served by Vite on localhost:5173
npm run tauri build    # installers (NSIS and MSI) in src-tauri/target/release/bundle/
```

Building the exe by hand:

```sh
npm run build
cd src-tauri
cargo build --release --features custom-protocol
```

Without `--features custom-protocol` the exe looks for the UI on `localhost:5173` instead of using the bundled files.

Cross-compiling from Linux works with the GNU target:

```sh
rustup target add x86_64-pc-windows-gnu   # plus mingw-w64
cargo build --release --target x86_64-pc-windows-gnu --features custom-protocol
```

The Telegram module needs `tdjson.dll` (TDLib) next to the exe. Release archives include it;
`scripts/build-tdlib-mingw.sh` builds it on Linux with MinGW-w64 (takes about half an hour).

The UI also runs in a normal browser with demo data, which is handy for styling: run `npm run dev`
and open `http://localhost:5173/?w=settings` (or `island`, `wheel`, `editor`, `lyrics`, `dock`).

Tests: `cargo test --lib` in `src-tauri`, and `npm run typecheck`.

## Where things are stored

| What | Where |
|---|---|
| Settings (one TOML per module, reloaded live) | `%APPDATA%\ShellPlus\` |
| Radial menus | `%APPDATA%\ShellPlus\wheels\*.wheel` |
| Logs, lyrics cache, screenshots, clipboard history, imported wallpapers | `%LOCALAPPDATA%\ShellPlus\` |
| Server passwords and key passphrases | Windows Credential Manager |

When reporting a bug, the newest file in `%LOCALAPPDATA%\ShellPlus\logs` helps a lot.

## How it works

- **Backend:** Rust and [Tauri 2](https://tauri.app), talking to Windows through the `windows` crate:
  SMTC for music, WASAPI loopback for audio-reactive wallpapers, the shell for icons, the Credential Manager for secrets,
  and [russh](https://github.com/Eugeny/russh) for SSH/SFTP.
- **Frontend:** React 19, TypeScript, Framer Motion, xterm.js, React Flow (menu editor), three.js and three-vrm (mascot).
- Overlay windows are transparent and pass clicks through everywhere except their visible parts (a hit-test thread
  toggles click-through as the cursor moves).
- Live wallpapers are embedded behind the desktop icons (the WorkerW technique, with a separate path for Windows 11 24H2).
- The Windows taskbar is hidden with its own autohide plus an invisible window shape, and restored on exit or after a crash.

## Known issues

- **Taskbar on multiple monitors.** Hiding the taskbar on a second monitor is unreliable, so by default ShellPlus turns off
  Windows' "Show my taskbar on all displays" while it runs and turns it back on when it exits.
- **Windows 11 24H2 wallpapers.** The desktop window layout changed in 24H2; the new embedding path is less tested.
- **Wallpaper Engine scenes** are rebuilt only partly: puppet-warp animation, scripts, text layers, most effects and
  some particle systems are skipped. Scenes that rely on them will look different.
- **Tray icons** of other apps can't be read reliably on Windows 11, so the dock opens the real Windows tray instead.
- **Notifications from other apps** need package identity. ShellPlus registers an unsigned sparse package next to its
  exe, which Windows accepts only with Developer Mode on. Without it the island shows only its own cards.
- **Background removal** in the file wheel works for plain backgrounds (product shots, screenshots), not for photos.
- The UI is in Russian for now. Translations are welcome.

## Contributing

Bug reports, ideas and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## Disclaimer

ShellPlus is an independent project. It isn't affiliated with or endorsed by Microsoft, Wallpaper Engine or LRCLIB.
Wallpaper Engine import is meant for wallpapers you own; please respect their authors' licenses.

## License

[Apache License 2.0](LICENSE). You may use, modify and distribute this software, including in
closed-source products, provided you keep the license and notices. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
