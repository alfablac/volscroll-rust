//! volscroll — scroll over the Windows taskbar to change the volume.
//! A Rust port of tb-vol-scroll (https://github.com/dvingerh/tb-vol-scroll).
//!
//! `settings`, `fonts` and `render` are platform independent (and unit-tested anywhere);
//! everything else talks to Win32 and only builds on Windows.

pub mod fonts;
pub mod render;
pub mod settings;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod taskbar;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod update;
#[cfg(windows)]
pub mod win;
