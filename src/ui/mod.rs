//! Secondary windows (egui), each started as `volscroll.exe --ui <kind>` so the tray
//! process stays a tiny, dependency-light Win32 program.

mod config;
mod devices;
mod slider;
mod updater;

use crate::fonts::FontCache;
use crate::render;
use crate::settings::Rgb;
use eframe::egui;
use std::sync::Arc;

pub const TITLE_CONFIG: &str = "Configuration (volscroll)";
pub const TITLE_DEVICES: &str = "Audio Playback Devices (volscroll)";
pub const TITLE_SLIDER: &str = "Volume Slider Control (volscroll)";
pub const TITLE_UPDATE: &str = "Update (volscroll)";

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

/// Use a modern system UI font (Segoe UI Variable on Windows 11) for the windows.
pub(crate) fn install_ui_font(ctx: &egui::Context, fonts: &FontCache) {
    for family in ["Segoe UI Variable Text", "Segoe UI"] {
        if let Some((bytes, index)) = fonts.face_bytes(family) {
            let mut defs = egui::FontDefinitions::default();
            let mut data = egui::FontData::from_owned(bytes);
            data.index = index;
            defs.font_data.insert("ui".into(), Arc::new(data));
            if let Some(v) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                v.insert(0, "ui".into());
            }
            ctx.set_fonts(defs);
            break;
        }
    }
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
