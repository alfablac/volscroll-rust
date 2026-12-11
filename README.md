<div align="center">
  <img src="assets/icon.png" width="96" alt="volscroll logo">

  # volscroll

  *Scroll over the Windows taskbar to change the volume.*

  [![Build](https://img.shields.io/github/actions/workflow/status/alfablac/volscroll-rust/build.yml?branch=main&style=flat-square)](https://github.com/alfablac/volscroll-rust/actions)
  [![Release](https://img.shields.io/github/v/release/alfablac/volscroll-rust?style=flat-square)](https://github.com/alfablac/volscroll-rust/releases/latest)
  [![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square)](#installation)
  [![Rust](https://img.shields.io/badge/Rust-stable-B7410E?style=flat-square)](https://www.rust-lang.org)
  [![License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

  [Features](#features) • [Screenshots](#screenshots) • [Installation](#installation) • [Usage](#usage) • [Customization](#customization) • [Building](#building-from-source)

  <br>

  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-behavior-light.png">
    <img src="docs/screenshots/settings-behavior-dark.png" width="820" alt="volscroll settings window">
  </picture>

</div>

A small, native tray app: put the mouse over the taskbar and use the wheel to change the system volume, mute, or switch the output device. It's a Rust rewrite of [tb-vol-scroll](https://github.com/dvingerh/tb-vol-scroll) that keeps every feature of the original and adds modern fonts, new tray and on-screen styles, and a proper installer.

## Features

- **Volume from the taskbar.** Scroll anywhere on any taskbar (primary or secondary monitor, any screen edge).
- **Modifier keys.** <kbd>Alt</kbd> for precise steps, <kbd>Ctrl</kbd> to mute/unmute, <kbd>Shift</kbd> to switch playback devices.
- **Live tray icon.** Shows the volume and mute state, with seven styles: Number, Badge, Ring, Ring + number, Bars, Speaker, Level meter.
- **Status bar near the cursor.** Four styles: Classic, Pill, Flyout (Windows 11 look), Minimal. It follows the cursor and auto-hides.
- **Any font.** Installed fonts at any weight (variable fonts supported) or your own `.ttf`/`.otf` files. Default is *Segoe UI Variable*.
- **Native-looking windows.** Settings, volume flyout and device list styled like Windows 11, following your light/dark mode and accent colour.
- **Volume flyout.** Mute button, slider, level meter and a shortcut to the output list, one click on the tray icon.
- **Playback devices window.** See all outputs and pick the default one.
- **Always on.** Starts with Windows by default and restarts itself if it ever crashes or stops responding.
- **Self-update** from GitHub releases.
- **Light footprint.** Single ~5 MB executable, no runtime, settings in a plain TOML file.

## Screenshots

<p align="center">
  <img src="docs/carousel.gif" width="820" alt="volscroll screenshots: in use on the taskbar, status bar and tray icon settings, playback devices, light mode, about and updates">
</p>

<details>
<summary>All screenshots</summary>

| | |
|---|---|
| ![In use](docs/screenshots/in-use.png) | ![Volume flyout](docs/screenshots/flyout-dark.png)<br>![Volume flyout, light](docs/screenshots/flyout-light.png) |
| ![Status bar settings](docs/screenshots/settings-statusbar-dark.png) | ![Tray icon settings](docs/screenshots/settings-tray-dark.png) |
| ![Playback devices](docs/screenshots/devices-dark.png) | ![Updates](docs/screenshots/updates-light.png) |
| ![Behavior, light mode](docs/screenshots/settings-behavior-light.png) | ![About](docs/screenshots/settings-about-light.png) |

</details>

## Installation

Download from the [latest release](https://github.com/alfablac/volscroll-rust/releases/latest):

| File | Use it when |
|---|---|
| `volscroll-setup-<version>.exe` | You want an installer: Start menu entry, optional autostart, uninstaller. Installs per user, no admin needed. |
| `volscroll-<version>-portable.zip` | You want to run it from any folder or a USB drive. Settings stay next to the exe. |
| `volscroll.exe` | You just want the executable (this is also what the built-in updater downloads). |

> [!NOTE]
> Windows SmartScreen may warn about an unrecognized app because the executable isn't code-signed. Choose **More info → Run anyway**.

## Usage

Start volscroll. An icon with the current volume appears in the notification area.

| Action | Result |
|---|---|
| Scroll over the taskbar | Volume up/down |
| <kbd>Alt</kbd> + scroll | Precise volume steps |
| <kbd>Ctrl</kbd> + scroll | Down mutes, up unmutes |
| <kbd>Shift</kbd> + scroll | Switch to the next/previous playback device |
| Left-click the tray icon | Open the volume slider |
| Middle-click the tray icon | Toggle mute |
| Right-click the tray icon | Menu: devices, volume mixer, settings, start with Windows, updates, restart (as admin), exit |

Below the *precise threshold* (10% by default) scrolling uses the precise step automatically, so fine adjustments at low volume come for free.

> [!TIP]
> On recent Windows 11 builds, scrolling over the built-in speaker icon also changes the volume. If you get double steps there, enable **Block the wheel event from reaching the taskbar** in the settings.

## Customization

Open **Configuration** from the tray menu. Changes apply immediately, and the status bar and tray icon pages show a live preview.

- **Behavior:** scroll steps, precise threshold, invert direction, enable/disable each hotkey, wrap-around when switching devices, handling scrolls while the taskbar is hidden, status bar timeout, start with Windows, run as administrator.
- **Status bar:** style, font, colour (solid or red→green gradient), text colour, opacity, padding, corner radius.
- **Tray icon:** style, how mute is shown (crossed speaker, red "M", or dimmed), font, colour/gradient, and an optional manual size, alignment and anti-aliasing override.
- **About:** app theme (system, dark or light), settings and fonts folders, reset to defaults, update check.

### Always on

volscroll is meant to just be there:

- The first launch turns on **Start with Windows** (the installer asks instead).
- `volscroll.exe` is a small supervisor that runs the actual tray process and starts it again if it crashes, is killed, or stops responding for 30 seconds. If it fails 5 times within a minute it gives up and tells you. That's why Task Manager shows two `volscroll.exe` processes.
- If the Windows audio service restarts, volscroll reconnects on its own. If Explorer restarts, the tray icon comes back.
- After Windows restarts for updates, volscroll is restored too.

Turn off **Keep volscroll running** under *Behavior → Startup and reliability* to disable the automatic restarts.

### Custom fonts

In the font picker, click **Load font file…** and choose a `.ttf`, `.otf` or `.ttc`. The file is copied to `%APPDATA%\volscroll\fonts`, so you can delete the original. You can also drop font files there, or in a `fonts\` folder next to the executable.

### Settings file

Settings live in `%APPDATA%\volscroll\volscroll.toml`. If a `volscroll.toml` file exists next to the executable (as in the portable zip), that one is used instead. Unknown or missing keys fall back to defaults, so the file can be edited by hand:

```toml
[behavior]
normal_step = 5
precise_step = 1
precise_threshold = 10

[tray]
style = "ring_number"     # number | badge | ring | ring_number | bars | speaker | level
mute_style = "speaker_cross"

[status_bar]
style = "flyout"          # classic | pill | flyout | minimal
font = { family = "Cascadia Code", size = 11.0, weight = 600 }
```

### Command-line arguments

| Argument | Effect |
|---|---|
| `trayless` | Run without a tray icon. Open the settings with `volscroll.exe --ui config`. |
| `--ui config` / `devices` / `slider` / `update` | Open one of the windows directly. |
| `--worker` | Internal: the tray process started by the supervisor. |

> [!WARNING]
> With **Request Administrator permissions on startup** enabled, Windows shows a UAC prompt each time volscroll starts with Windows. Elevation is only needed for scrolling while an elevated window has focus.

## Building from source

Requirements: Windows 10/11 and the [Rust toolchain](https://rustup.rs) (stable, MSVC).

```sh
git clone https://github.com/alfablac/volscroll-rust.git
cd volscroll-rust
cargo build --release        # target\release\volscroll.exe
cargo test
```

To build the installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```sh
iscc /DAppVersion=1.0.0 installer\volscroll.iss   # target\installer\volscroll-setup-1.0.0.exe
```

`cargo run --example preview` renders every style into `docs/styles.png`, and `cargo run -- --ui config` opens the settings window with simulated audio devices. Both work on any OS because the drawing and UI code are platform independent.

### Releasing

Bump `version` in `Cargo.toml`, commit, then tag and push:

```sh
git tag v1.0.1
git push origin v1.0.1
```

GitHub Actions lints, tests and builds the exe, installer and portable zip, then attaches them to a new release.

## How it works

| Module | Role |
|---|---|
| `supervisor.rs` | Starts the tray process, restarts it after a crash or hang, single-instance lock |
| `app.rs` | Tray process: hidden Win32 window, `Shell_NotifyIcon`, a low-level mouse hook on its own thread, scroll actions |
| `audio.rs` | Core Audio (`IAudioEndpointVolume`, `IAudioMeterInformation`, `IMMNotificationClient`) and `IPolicyConfig` for switching the default device |
| `render.rs` | Tray icons and status bars drawn with [tiny-skia](https://github.com/RazrFalcon/tiny-skia) and [ab_glyph](https://github.com/alexheretic/ab-glyph) |
| `overlay.rs` | The status bar as a click-through, per-pixel-alpha layered window |
| `ui/` | Settings, devices, flyout and update windows in [egui](https://github.com/emilk/egui) with a Windows 11 theme (`ui/theme.rs`), started as `volscroll.exe --ui <kind>` so the tray process stays lean |

## Acknowledgements

Based on [tb-vol-scroll](https://github.com/dvingerh/tb-vol-scroll) by dvingerh.

## Style gallery

Every tray icon style (on a dark and a light taskbar, at 32 px and 16 px) and status bar style, rendered by `cargo run --example preview`:

![Tray icon and status bar styles](docs/styles.png)
