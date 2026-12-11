# volscroll-rust

Scroll over the Windows taskbar to change the system volume.
A Rust port of [tb-vol-scroll](https://github.com/dvingerh/tb-vol-scroll) by dvingerh, with modern/custom fonts, several tray-icon and status-bar styles, and "Start with Windows".

![All tray icon and status bar styles](docs/styles.png)

## Features

Everything tb-vol-scroll does:

| Action | Result |
|---|---|
| Scroll over the taskbar | Volume up/down (normal step, or the precise step below the threshold) |
| Hold **ALT** + scroll | Precise volume steps |
| Hold **CTRL** + scroll | Down mutes, up unmutes |
| Hold **SHIFT** + scroll | Switch between playback devices |
| Left-click tray icon | Volume Slider Control (slider, mute button, peak meter) |
| Middle-click tray icon | Toggle mute |
| Right-click tray icon | Menu |

- Works on the primary and secondary taskbars, at any edge (bottom, top, left, right).
- Status bar near the cursor while scrolling: volume, "Device: Muted/Unmuted", "(2/3) Device: Active". It follows the cursor along the taskbar and auto-hides.
- Tray icon shows the current volume (red→green gradient by default), a mute indicator, or "X" when no device is available. Tooltip: `Device (Bluetooth): 42%`.
- Tray menu: Audio Playback Devices, System Volume Mixer, Volume Slider Control, Configuration, Check for Updates, Open Current/Startup Directory, Restart, Restart (Administrator), Exit.
- Configuration (all options of the original): scroll steps, precise threshold, invert direction, enable/disable each hotkey, ignore taskbar visibility, status bar on/off, auto-hide time, colours (solid or gradient), text colour, opacity, padding, fonts, tray icon size/alignment/hinting override, request administrator on startup.
- Reacts to devices being added/removed and to default-device/volume changes made elsewhere.
- Single instance, `trayless` argument, self-update from GitHub releases.

New in this port:

1. **Modern and custom fonts.** Any installed font (defaults to *Segoe UI Variable*), at any weight 100–900 (variable fonts are instanced at that weight), italic or not. Load your own `.ttf`/`.otf` with **Load font file…** in the font picker, or drop files in `%APPDATA%\volscroll\fonts` (or a `fonts\` folder next to the exe).
2. **Tray icon styles** with volume and mute: Number, Badge, Ring gauge, Ring + number, Bars, Speaker + waves, Level meter. Mute can be shown as a crossed speaker, a red "M", or the current style dimmed with a slash.
   **Status bar styles:** Classic (the original growing bar), Pill, Flyout (Windows 11 look), Minimal. Corner radius is configurable.
3. **Start with Windows** from the tray menu or the Behavior tab (HKCU `Run` key; the entry is repaired automatically if you move the exe).

Also: the Shift-switch can wrap around, and the wheel event can optionally be blocked from reaching the taskbar (useful on Windows 11 builds where scrolling over the speaker icon already changes the volume).

## Install

Download `volscroll.exe` from [Releases](https://github.com/alfablac/volscroll-rust/releases) and run it. No installer, no runtime needed.

Settings are stored in `%APPDATA%\volscroll\volscroll.toml`. For a portable setup, put an (even empty) `volscroll.toml` next to the exe.

Arguments: `trayless` runs without a tray icon (open the settings with `volscroll.exe --ui config`).

> With *Request Administrator permissions on startup* enabled, Windows shows a UAC prompt every time it starts from the Run key. Scrolling works without elevation, except while an elevated window has focus.

## Build

```sh
cargo build --release          # target\release\volscroll.exe
cargo test
cargo run --example preview    # renders docs/styles.png (works on any OS)
```

Pushing a tag such as `v1.0.1` makes GitHub Actions build and publish a release; the built-in updater picks up its `.exe`.

## How it's built

- `app.rs`: tray process — hidden Win32 window, `Shell_NotifyIcon`, a `WH_MOUSE_LL` hook on its own thread, scroll actions.
- `audio.rs`: Core Audio (`IAudioEndpointVolume`, `IAudioMeterInformation`, `IMMNotificationClient`) and `IPolicyConfig` for switching the default device.
- `render.rs`: tray icons and status bars drawn with tiny-skia + ab_glyph (platform independent).
- `overlay.rs`: the status bar as a click-through per-pixel-alpha layered window.
- `ui/`: Configuration, Audio Playback Devices, Volume Slider and Update windows in egui. They run as `volscroll.exe --ui <kind>`, so the tray process stays small.

## Credits

Original idea and design: [tb-vol-scroll](https://github.com/dvingerh/tb-vol-scroll) (MIT) by dvingerh.
