# Kancil Garap

A to-do app for Windows, macOS, and Linux, in the Kancil design system. The window title is
Kancil. The package name is Kancil Garap, so that the app installs beside the Kancil desktop app.

## Status

| Part | State |
|------|-------|
| App shell: window, tray icon, close to tray, one running copy | Built |
| Start at login, with a toggle in **Settings** | Built |
| Test notification from **Settings** | Built |
| Tasks and events: storage, create, read, update, delete | Built |
| Event reminders | Built |

## Requirements

- Node 24 or newer, and pnpm 11
- Rust, installed with `rustup`
- Windows: Microsoft C++ Build Tools
- macOS: Xcode Command Line Tools (`xcode-select --install`)
- Ubuntu: the packages that the next command installs

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev
```

## Run it from source

```bash
pnpm install
```

```bash
pnpm tauri dev
```

The first build takes a few minutes. A debug build does not turn on start at login by itself.

## Build an installer

```bash
pnpm tauri build
```

Tauri writes the installer to `src-tauri/target/release/bundle/`. Tauri does not cross-compile, so
build on each OS that you want an installer for.

## Installers from GitHub

The **Build** workflow runs the tests, then builds installers on Linux, Windows, and macOS. It runs
on each push to `main` and on each pull request. Download the installers from the **Artifacts**
section of a workflow run.

To publish a version, push a tag that starts with `v`. The workflow then creates a draft release
with all the installers. Check the draft on GitHub, then publish it.

```bash
git tag v0.1.0
```

```bash
git push origin v0.1.0
```

The tag does not set the version inside the app. Change `version` in `src-tauri/tauri.conf.json`
first.

The installers are not signed. Windows shows a SmartScreen warning, and macOS refuses to open the
app until you allow it in **System Settings**, under **Privacy & Security**.

## How it behaves

- When you close the window, the app hides the window and stays in the tray. To exit, choose
  **Quit** in the tray menu.
- When you start the app a second time, the app shows the window of the copy that already runs.
- The start-at-login entry passes `--minimized`, so the app starts in the tray after login.
- The installed app turns on start at login the first time it runs. If you turn it off in
  **Settings**, it stays off.

## Design tokens

`design/tokens.json` is a copy of the tokens of the Kancil design system. `src/tokens.css` is
generated from that copy. Do not edit `src/tokens.css` by hand, and do not write raw colour values
in `src/styles.css`.

```bash
pnpm run tokens
```
