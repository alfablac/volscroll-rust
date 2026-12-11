//! Persistent configuration (TOML), shared by the tray process and the UI windows.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::path::PathBuf;

/// RGB colour, stored as `"#RRGGBB"` in the config file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const SKY_BLUE: Rgb = Rgb(135, 206, 235);
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn from_hex(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    /// Relative luminance (0..1), used to choose readable text on a coloured background.
    pub fn luminance(self) -> f32 {
        (0.2126 * self.0 as f32 + 0.7152 * self.1 as f32 + 0.0722 * self.2 as f32) / 255.0
    }

    pub fn contrast_text(self) -> Rgb {
        if self.luminance() > 0.55 {
            Rgb::BLACK
        } else {
            Rgb::WHITE
        }
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::from_hex(&s).ok_or_else(|| serde::de::Error::custom(format!("invalid colour '{s}'")))
    }
}

/// Red (0%) → yellow (50%) → green (100%), same formula as tb-vol-scroll.
pub fn gradient(percentage: f32) -> Rgb {
    let p = percentage.clamp(0.0, 100.0) as f64;
    let r = if p > 50.0 { 1.0 - 2.0 * (p - 50.0) / 100.0 } else { 1.0 } * 255.0;
    let g = if p > 50.0 { 1.0 } else { 2.0 * p / 100.0 } * 255.0;
    Rgb(r.clamp(0.0, 255.0) as u8, g.clamp(0.0, 255.0) as u8, 0)
}

/// A font choice: either a system family or a font file (custom fonts).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FontSpec {
    /// Family name, e.g. "Segoe UI Variable Display", "Inter", "Cascadia Code".
    pub family: String,
    /// Size in points (converted to pixels with the monitor DPI).
    pub size: f32,
    /// 100 (thin) … 900 (black). Variable fonts are instanced at this weight.
    pub weight: u16,
    pub italic: bool,
    /// Optional path to a .ttf/.otf file. When set it wins over `family`.
    pub file: Option<String>,
}

impl Default for FontSpec {
    fn default() -> Self {
        FontSpec { family: "Segoe UI Variable Display".into(), size: 10.0, weight: 600, italic: false, file: None }
    }
}

impl FontSpec {
    pub fn describe(&self) -> String {
        let name = match &self.file {
            Some(f) => std::path::Path::new(f)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| f.clone()),
            None => self.family.clone(),
        };
        format!("{name}; {}{}; {}pt", weight_name(self.weight), if self.italic { " Italic" } else { "" }, self.size)
    }
}

pub fn weight_name(w: u16) -> &'static str {
    match w {
        0..=149 => "Thin",
        150..=249 => "ExtraLight",
        250..=349 => "Light",
        350..=449 => "Regular",
        450..=549 => "Medium",
        550..=649 => "SemiBold",
        650..=749 => "Bold",
        750..=849 => "ExtraBold",
        _ => "Black",
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrayStyle {
    /// Volume number (classic tb-vol-scroll look).
    Number,
    /// Number on a rounded coloured badge.
    Badge,
    /// Circular gauge without text.
    Ring,
    /// Circular gauge with the number inside.
    RingNumber,
    /// Five ascending bars, like a signal meter.
    Bars,
    /// Speaker glyph with 0–3 sound waves.
    Speaker,
    /// Vertical level meter (battery-like).
    Level,
}

impl TrayStyle {
    pub const ALL: [TrayStyle; 7] = [
        TrayStyle::Number,
        TrayStyle::Badge,
        TrayStyle::Ring,
        TrayStyle::RingNumber,
        TrayStyle::Bars,
        TrayStyle::Speaker,
        TrayStyle::Level,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TrayStyle::Number => "Number",
            TrayStyle::Badge => "Badge (number on colour)",
            TrayStyle::Ring => "Ring gauge",
            TrayStyle::RingNumber => "Ring gauge + number",
            TrayStyle::Bars => "Bars",
            TrayStyle::Speaker => "Speaker + waves",
            TrayStyle::Level => "Level meter",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MuteStyle {
    /// Speaker glyph crossed out in red.
    SpeakerCross,
    /// A red "M" (classic tb-vol-scroll look).
    Letter,
    /// The normal style greyed out with a slash through it.
    Dimmed,
}

impl MuteStyle {
    pub const ALL: [MuteStyle; 3] = [MuteStyle::SpeakerCross, MuteStyle::Letter, MuteStyle::Dimmed];
    pub fn label(self) -> &'static str {
        match self {
            MuteStyle::SpeakerCross => "Crossed speaker",
            MuteStyle::Letter => "Letter \"M\"",
            MuteStyle::Dimmed => "Dimmed + slash",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BarStyle {
    /// Rectangle that grows with the volume (classic tb-vol-scroll look).
    Classic,
    /// Rounded pill with a progress fill behind the text.
    Pill,
    /// Windows 11-like flyout: speaker, slider track and number.
    Flyout,
    /// Small number with a thin progress line underneath.
    Minimal,
}

impl BarStyle {
    pub const ALL: [BarStyle; 4] = [BarStyle::Classic, BarStyle::Pill, BarStyle::Flyout, BarStyle::Minimal];
    pub fn label(self) -> &'static str {
        match self {
            BarStyle::Classic => "Classic (growing bar)",
            BarStyle::Pill => "Pill",
            BarStyle::Flyout => "Flyout (Windows 11)",
            BarStyle::Minimal => "Minimal",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Behavior {
    pub normal_step: u32,
    pub precise_step: u32,
    /// Below this volume the precise step is used automatically.
    pub precise_threshold: u32,
    pub invert_scroll: bool,
    /// Hold CTRL: scroll down mutes, scroll up unmutes.
    pub ctrl_mute: bool,
    /// Hold ALT: precise volume steps.
    pub alt_precise: bool,
    /// Hold SHIFT: switch the default playback device.
    pub shift_device: bool,
    /// Wrap around when switching past the first/last device.
    pub device_switch_wrap: bool,
    /// Handle scrolling over the taskbar area even when it is hidden/covered.
    pub ignore_taskbar_visibility: bool,
    /// Swallow the wheel event so the taskbar does not also receive it.
    pub consume_wheel: bool,
    /// Show the status bar near the cursor while scrolling.
    pub show_status_bar: bool,
    pub auto_hide_ms: u32,
    /// Restart elevated on startup (needed to scroll over elevated windows' taskbar previews).
    pub request_admin: bool,
    /// Restart volscroll automatically if it crashes or stops responding.
    pub keep_alive: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Behavior {
            normal_step: 5,
            precise_step: 1,
            precise_threshold: 10,
            invert_scroll: false,
            ctrl_mute: true,
            alt_precise: true,
            shift_device: true,
            device_switch_wrap: false,
            ignore_taskbar_visibility: false,
            consume_wheel: false,
            show_status_bar: true,
            auto_hide_ms: 1000,
            request_admin: false,
            keep_alive: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct StatusBar {
    pub style: BarStyle,
    pub font: FontSpec,
    pub color: Rgb,
    pub color_gradient: bool,
    pub text_color: Rgb,
    pub text_gradient: bool,
    /// 0.1 … 1.0
    pub opacity: f32,
    pub padding_w: u32,
    pub padding_h: u32,
    /// Corner radius in px (ignored by the Classic style).
    pub corner_radius: u32,
}

impl Default for StatusBar {
    fn default() -> Self {
        StatusBar {
            style: BarStyle::Flyout,
            font: FontSpec { size: 10.0, ..FontSpec::default() },
            color: Rgb::SKY_BLUE,
            color_gradient: true,
            text_color: Rgb::BLACK,
            text_gradient: false,
            opacity: 1.0,
            padding_w: 5,
            padding_h: 5,
            corner_radius: 8,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Tray {
    pub style: TrayStyle,
    pub mute_style: MuteStyle,
    pub font: FontSpec,
    pub color: Rgb,
    pub color_gradient: bool,
    /// Background for the Badge style when gradient is off; text colour is chosen automatically.
    pub badge_color: Rgb,
    /// Use the values below instead of automatic sizing.
    pub override_auto: bool,
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub antialias: bool,
}

impl Default for Tray {
    fn default() -> Self {
        Tray {
            style: TrayStyle::Number,
            mute_style: MuteStyle::SpeakerCross,
            font: FontSpec { size: 36.0, ..FontSpec::default() },
            color: Rgb::SKY_BLUE,
            color_gradient: true,
            badge_color: Rgb(0, 120, 212),
            override_auto: false,
            width: 32,
            height: 32,
            offset_x: 0,
            offset_y: 0,
            antialias: true,
        }
    }
}

/// Colour scheme of the settings/slider/devices windows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the Windows "app mode" (light/dark).
    #[default]
    System,
    Dark,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Dark, Theme::Light];
    pub fn label(self) -> &'static str {
        match self {
            Theme::System => "Use system setting",
            Theme::Dark => "Dark",
            Theme::Light => "Light",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Ui {
    pub theme: Theme,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Settings {
    pub behavior: Behavior,
    pub status_bar: StatusBar,
    pub tray: Tray,
    pub ui: Ui,
    /// Set after the first launch (when "Start with Windows" is switched on by default).
    pub first_run_done: bool,
}

const FILE_NAME: &str = "volscroll.toml";

/// Portable mode when `volscroll.toml` sits next to the executable, otherwise `%APPDATA%\volscroll`.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = exe_dir() {
        if dir.join(FILE_NAME).exists() {
            return dir;
        }
    }
    match std::env::var_os("APPDATA") {
        Some(a) => PathBuf::from(a).join("volscroll"),
        None => exe_dir().unwrap_or_else(|| PathBuf::from(".")),
    }
}

pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|p| p.to_path_buf())
}

pub fn config_path() -> PathBuf {
    config_dir().join(FILE_NAME)
}

/// Folder scanned for custom fonts (in addition to `fonts\` next to the exe).
pub fn fonts_dir() -> PathBuf {
    config_dir().join("fonts")
}

impl Settings {
    pub fn load() -> Settings {
        match std::fs::read_to_string(config_path()) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = Settings::default();
        let t = toml::to_string_pretty(&s).unwrap();
        let back: Settings = toml::from_str(&t).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let s: Settings = toml::from_str("[tray]\nstyle = \"ring\"\n").unwrap();
        assert_eq!(s.tray.style, TrayStyle::Ring);
        assert_eq!(s.behavior.normal_step, 5);
    }

    #[test]
    fn gradient_matches_original() {
        assert_eq!(gradient(0.0), Rgb(255, 0, 0));
        assert_eq!(gradient(50.0), Rgb(255, 255, 0));
        assert_eq!(gradient(100.0), Rgb(0, 255, 0));
    }
}
