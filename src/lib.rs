//! volscroll — scroll over the Windows taskbar to change the volume.
//! A Rust port of tb-vol-scroll (https://github.com/dvingerh/tb-vol-scroll).
//!
//! `settings`, `fonts`, `render` and `ui` are platform independent; the rest talks to Win32.
//! On other systems `stub` stands in for the Win32 modules so the windows can be previewed.

pub mod fonts;
pub mod render;
pub mod settings;
pub mod ui;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod supervisor;
#[cfg(windows)]
pub mod taskbar;
#[cfg(windows)]
pub mod update;
#[cfg(windows)]
pub mod win;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::{audio, autostart, taskbar, update, win};
