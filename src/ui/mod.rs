//! Secondary windows (egui with a Windows 11 look), each started as
//! `volscroll.exe --ui <kind>` so the tray process stays a small Win32 program.

mod config;
mod devices;
mod slider;
pub mod theme;
mod updater;

use crate::render;
use crate::settings::Rgb;
use eframe::egui;
use std::sync::Arc;

pub const TITLE_CONFIG: &str = "volscroll settings";
pub const TITLE_DEVICES: &str = "Playback devices - volscroll";
pub const TITLE_SLIDER: &str = "Volume - volscroll";
pub const TITLE_UPDATE: &str = "Updates - volscroll";

pub fn run(kind: &str) -> i32 {
    crate::win::init_com();
    let r = match kind {
        "config" => config::run(),
        "devices" => devices::run(),
        "slider" => slider::run(),
        "update" => updater::run(),
        _ => return 2,
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Open another volscroll window (e.g. "devices" from the volume flyout).
pub(crate) fn open_window(kind: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(["--ui", kind]).spawn();
    }
}

/// Window icon: the speaker glyph.
pub(crate) fn window_icon() -> Arc<egui::IconData> {
    let pm = render::speaker_icon(64, Rgb::SKY_BLUE, 3, false);
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for p in pm.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Arc::new(egui::IconData { rgba, width: 64, height: 64 })
}

pub(crate) fn texture(ctx: &egui::Context, name: &str, pm: &tiny_skia::Pixmap, nearest: bool) -> egui::TextureHandle {
    let img = egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
    let opts = if nearest { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
    ctx.load_texture(name, img, opts)
}

pub(crate) fn rgb_to_arr(c: Rgb) -> [u8; 3] {
    [c.0, c.1, c.2]
}

pub(crate) fn arr_to_rgb(a: [u8; 3]) -> Rgb {
    Rgb(a[0], a[1], a[2])
}

pub(crate) fn rgb_to_color32(c: Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(c.0, c.1, c.2)
}

pub(crate) fn color32_to_rgb(c: egui::Color32) -> Rgb {
    Rgb(c.r(), c.g(), c.b())
}

/// Native-frame styling (dark title bar, caption colour) once the window exists.
pub(crate) fn style_frame(frame_no: u32, title: &str, p: &theme::Pal) {
    if frame_no == 1 || frame_no == 10 {
        crate::win::style_window(title, p.dark, p.bg_rgb);
    }
}
