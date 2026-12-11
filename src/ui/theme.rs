//! Windows 11 (Fluent) look for the egui windows: system light/dark mode and accent colour,
//! Segoe UI Variable + Segoe Fluent Icons, and the controls the Settings app uses
//! (setting cards, toggle switches, navigation items, sliders, accent buttons).

use crate::fonts::FontCache;
use crate::settings::{Rgb, Theme};
use crate::win;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Rect, Response, RichText, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui, Widget,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Segoe Fluent Icons / Segoe MDL2 Assets code points.
pub mod icon {
    pub const SETTINGS: char = '\u{E713}';
    pub const VOLUME: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
    pub const VOLUME0: char = '\u{E992}';
    pub const VOLUME1: char = '\u{E993}';
    pub const VOLUME2: char = '\u{E994}';
    pub const VOLUME3: char = '\u{E995}';
    pub const SPEAKERS: char = '\u{E7F5}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const MONITOR: char = '\u{E7F4}';
    pub const PERSONALIZE: char = '\u{E771}';
    pub const INFO: char = '\u{E946}';
    pub const SYNC: char = '\u{E895}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const POWER: char = '\u{E7E8}';
    pub const FONT: char = '\u{E8D2}';
    pub const COLOR: char = '\u{E790}';
    pub const FOLDER: char = '\u{E838}';
    pub const RESET: char = '\u{E777}';
    pub const MOUSE: char = '\u{E962}';
    pub const LINK: char = '\u{E71B}';
    pub const CHECK: char = '\u{E73E}';
}

#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub card_border: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_pressed: Color32,
    pub control_border: Color32,
    pub nav_selected: Color32,
    pub nav_hover: Color32,
    pub popup: Color32,
    pub rail: Color32,
    pub thumb: Color32,
    pub bg_rgb: Rgb,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn palette(dark: bool, accent: Rgb) -> Pal {
    let accent = c(accent.0, accent.1, accent.2);
    if dark {
        Pal {
            dark,
            bg: c(0x20, 0x20, 0x20),
            card: c(0x2B, 0x2B, 0x2B),
            card_hover: c(0x32, 0x32, 0x32),
            card_border: c(0x1D, 0x1D, 0x1D),
            text: c(0xFF, 0xFF, 0xFF),
            text2: c(0xC5, 0xC5, 0xC5),
            text3: c(0x78, 0x78, 0x78),
            accent,
            on_accent: c(0, 0, 0),
            control: c(0x2D, 0x2D, 0x2D),
            control_hover: c(0x32, 0x32, 0x32),
            control_pressed: c(0x27, 0x27, 0x27),
            control_border: c(0x3A, 0x3A, 0x3A),
            nav_selected: c(0x2D, 0x2D, 0x2D),
            nav_hover: c(0x29, 0x29, 0x29),
            popup: c(0x2C, 0x2C, 0x2C),
            rail: c(0x9A, 0x9A, 0x9A),
            thumb: c(0x45, 0x45, 0x45),
            bg_rgb: Rgb(0x20, 0x20, 0x20),
        }
    } else {
        Pal {
            dark,
            bg: c(0xF3, 0xF3, 0xF3),
            card: c(0xFB, 0xFB, 0xFB),
            card_hover: c(0xF6, 0xF6, 0xF6),
            card_border: c(0xE5, 0xE5, 0xE5),
            text: c(0x1B, 0x1B, 0x1B),
            text2: c(0x5F, 0x5F, 0x5F),
            text3: c(0xA0, 0xA0, 0xA0),
            accent,
            on_accent: c(0xFF, 0xFF, 0xFF),
            control: c(0xFD, 0xFD, 0xFD),
            control_hover: c(0xF9, 0xF9, 0xF9),
            control_pressed: c(0xF5, 0xF5, 0xF5),
            control_border: c(0xE0, 0xE0, 0xE0),
            nav_selected: c(0xEA, 0xEA, 0xEA),
            nav_hover: c(0xED, 0xED, 0xED),
            popup: c(0xF9, 0xF9, 0xF9),
            rail: c(0x86, 0x86, 0x86),
            thumb: c(0xFF, 0xFF, 0xFF),
            bg_rgb: Rgb(0xF3, 0xF3, 0xF3),
        }
    }
}

pub fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::System => win::system_dark_mode(),
        Theme::Dark => true,
        Theme::Light => false,
    }
}

pub fn title_style() -> TextStyle {
    TextStyle::Name("title".into())
}
pub fn subtitle_style() -> TextStyle {
    TextStyle::Name("subtitle".into())
}
pub fn strong_style() -> TextStyle {
    TextStyle::Name("strong".into())
}
pub fn icon_family() -> FontFamily {
    FontFamily::Name("icons".into())
}
fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Which icon font is loaded. Windows always has a Segoe one; the open-source
/// "Fluent System Icons" (MIT) is only a stand-in for previews on other systems.
#[derive(Clone, Copy, PartialEq)]
enum IconFont {
    None,
    Segoe,
    FluentOpen,
}

/// Segoe code point → Fluent System Icons code point (preview fallback only).
fn map_open(ch: char) -> char {
    let c = match ch {
        icon::SETTINGS => 0xF6A9,
        icon::VOLUME | icon::VOLUME2 | icon::VOLUME3 | icon::SPEAKERS => 0xEB42,
        icon::MUTE => 0xEB4A,
        icon::VOLUME0 => 0xEB38,
        icon::VOLUME1 => 0xEB3D,
        icon::HEADPHONES => 0xE6EE,
        icon::MONITOR => 0xF359,
        icon::PERSONALIZE => 0xF592,
        icon::INFO => 0xF4A3,
        icon::SYNC => 0xF190,
        icon::CHEVRON_RIGHT => 0xF2B0,
        icon::KEYBOARD => 0xF4B8,
        icon::POWER => 0xF60E,
        icon::FONT => 0xF7E4,
        icon::COLOR => 0xF2F5,
        icon::FOLDER => 0xF42E,
        icon::RESET => 0xF19F,
        icon::MOUSE => 0xE443,
        icon::LINK => 0xF4E4,
        icon::CHECK => 0xF294,
        other => other as u32,
    };
    char::from_u32(c).unwrap_or(ch)
}

/// Load Segoe UI Variable (body), Segoe UI Semibold (titles) and the Fluent icon font.
pub fn install_fonts(ctx: &egui::Context, fonts: &FontCache) {
    let mut defs = FontDefinitions::default();
    let add = |name: &str, candidates: &[(&str, u16)], defs: &mut FontDefinitions| -> bool {
        for (family, weight) in candidates {
            if let Some((bytes, index)) = fonts.face_bytes_weight(family, *weight) {
                let mut data = FontData::from_owned(bytes);
                data.index = index;
                defs.font_data.insert(name.into(), Arc::new(data));
                return true;
            }
        }
        false
    };
    let ui =
        add("ui", &[("Segoe UI Variable Text", 400), ("Segoe UI", 400), ("Inter", 400), ("Open Sans", 400)], &mut defs);
    let sb = add("semibold", &[("Segoe UI", 600), ("Inter", 600), ("Open Sans", 600)], &mut defs);
    let icon_font = if add("icons", &[("Segoe Fluent Icons", 400), ("Segoe MDL2 Assets", 400)], &mut defs) {
        IconFont::Segoe
    } else if add("icons", &[("FluentSystemIcons-Regular", 400)], &mut defs) {
        IconFont::FluentOpen
    } else {
        IconFont::None
    };
    let icons = icon_font != IconFont::None;
    let prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut body = prop.clone();
    if ui {
        body.insert(0, "ui".into());
    }
    let mut bold = body.clone();
    if sb {
        bold.insert(0, "semibold".into());
    }
    defs.families.insert(FontFamily::Proportional, body);
    defs.families.insert(semibold(), bold);
    defs.families.insert(icon_family(), if icons { vec!["icons".into()] } else { prop });
    ctx.set_fonts(defs);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("icon_font"), icon_font));
}

/// Apply the Fluent palette and metrics to the context.
pub fn apply(ctx: &egui::Context, p: &Pal) {
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    let mut style = (*ctx.style()).clone();
    let styles: BTreeMap<TextStyle, FontId> = [
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        (TextStyle::Heading, FontId::new(20.0, semibold())),
        (title_style(), FontId::new(28.0, semibold())),
        (subtitle_style(), FontId::new(20.0, semibold())),
        (strong_style(), FontId::new(14.0, semibold())),
    ]
    .into();
    style.text_styles = styles;
    let s = &mut style.spacing;
    s.item_spacing = vec2(8.0, 4.0);
    s.button_padding = vec2(12.0, 5.0);
    s.interact_size = vec2(40.0, 32.0);
    s.combo_width = 200.0;
    s.slider_width = 200.0;
    s.menu_margin = Margin::same(6);
    s.window_margin = Margin::same(16);
    s.text_edit_width = 220.0;
    s.scroll = egui::style::ScrollStyle::floating();

    let v = &mut style.visuals;
    *v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0_f32, p.control_border);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow =
        Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if p.dark { 110 } else { 40 }) };
    v.popup_shadow =
        Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }) };
    v.extreme_bg_color = if p.dark { c(0x1E, 0x1E, 0x1E) } else { c(0xFF, 0xFF, 0xFF) };
    v.faint_bg_color = p.card;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(if p.dark { 0.45 } else { 0.35 });
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.slider_trailing_fill = true;
    v.striped = false;
    let r = CornerRadius::same(4);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.card_border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;
    for (wv, fill) in [
        (&mut w.inactive, p.control),
        (&mut w.hovered, p.control_hover),
        (&mut w.active, p.control_pressed),
        (&mut w.open, p.control_pressed),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0_f32, p.control_border);
        wv.fg_stroke = Stroke::new(1.0_f32, p.text);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text2);
    ctx.set_style(style);
}

/// Fonts + palette in one go. Returns the palette for custom painting.
pub fn setup(ctx: &egui::Context, fonts: &FontCache, theme: Theme) -> Pal {
    install_fonts(ctx, fonts);
    let dark = is_dark(theme);
    let p = palette(dark, win::accent_color(dark));
    apply(ctx, &p);
    p
}

fn icon_font(ui: &Ui) -> IconFont {
    ui.ctx().data(|d| d.get_temp::<IconFont>(egui::Id::new("icon_font"))).unwrap_or(IconFont::None)
}

pub fn has_icons(ui: &Ui) -> bool {
    icon_font(ui) != IconFont::None
}

fn icon_char(ui: &Ui, ch: char) -> char {
    if icon_font(ui) == IconFont::FluentOpen {
        map_open(ch)
    } else {
        ch
    }
}

/// An icon glyph (blank space if the icon font is missing).
pub fn glyph(ui: &mut Ui, ch: char, size: f32, color: Color32) -> Response {
    if has_icons(ui) {
        let ch = icon_char(ui, ch);
        ui.add(
            egui::Label::new(RichText::new(ch.to_string()).font(FontId::new(size, icon_family())).color(color))
                .selectable(false),
        )
    } else {
        ui.allocate_response(vec2(size, size), Sense::hover())
    }
}

fn paint_glyph(ui: &Ui, ch: char, center: egui::Pos2, size: f32, color: Color32) {
    if has_icons(ui) {
        let ch = icon_char(ui, ch);
        ui.painter().text(center, Align2::CENTER_CENTER, ch, FontId::new(size, icon_family()), color);
    }
}

/// Windows 11 toggle switch with the "On/Off" label on its left, like the Settings app.
pub fn toggle(ui: &mut Ui, p: &Pal, on: &mut bool) -> Response {
    toggle_labeled(ui, p, on, None)
}

/// Toggle with a fixed label instead of "On/Off" (e.g. "Gradient").
pub fn toggle_labeled(ui: &mut Ui, p: &Pal, on: &mut bool, fixed: Option<&str>) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let rtl = ui.layout().prefer_right_to_left();
        let text = RichText::new(fixed.unwrap_or(if *on { "On" } else { "Off" })).color(p.text);
        let mut label = None;
        if !rtl {
            label = Some(ui.add(egui::Label::new(text.clone()).selectable(false).sense(Sense::click())));
        }
        let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
        if rtl {
            label = Some(ui.add(egui::Label::new(text).selectable(false).sense(Sense::click())));
        }
        let label = label.unwrap();
        if resp.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
        let painter = ui.painter();
        let enabled = ui.is_enabled();
        let hover = resp.hovered() && enabled;
        let r = rect.height() / 2.0;
        if *on {
            let fill = if enabled { p.accent } else { p.text3 };
            painter.rect_filled(rect, r, if hover { fill.gamma_multiply(0.9) } else { fill });
        } else {
            let fill = if hover { p.control_hover } else { Color32::TRANSPARENT };
            painter.rect(
                rect,
                r,
                fill,
                Stroke::new(1.0_f32, if enabled { p.text2 } else { p.text3 }),
                StrokeKind::Inside,
            );
        }
        let knob = if hover { 7.0 } else { 6.0 };
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        let knob_color = if *on {
            p.on_accent
        } else if enabled {
            p.text2
        } else {
            p.text3
        };
        painter.circle_filled(pos2(x, rect.center().y), knob, knob_color);
        if label.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        resp
    })
    .inner
}

/// A Settings-app style card: optional icon, title and description on the left, controls on the right.
pub fn card<R>(
    ui: &mut Ui,
    p: &Pal,
    icon: Option<char>,
    title: &str,
    desc: Option<&str>,
    right: impl FnOnce(&mut Ui) -> R,
) -> R {
    let min_h = if desc.is_some() { 68.0 } else { 52.0 };
    let r = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .corner_radius(4)
        .inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 10 })
        .show(ui, |ui| {
            let total = ui.available_width();
            ui.set_min_width(total);
            ui.horizontal(|ui| {
                ui.set_min_height(min_h - 20.0);
                // Left: icon + text, wrapping within what's left after the controls.
                // Give the text everything the controls didn't use last frame.
                let id = ui.id().with(title);
                let right_w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(220.0);
                let left_w = (total - right_w - 24.0).max(total * 0.4);
                ui.allocate_ui_with_layout(
                    vec2(left_w, min_h - 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if let Some(ic) = icon {
                            ui.add_space(4.0);
                            glyph(ui, ic, 20.0, p.text);
                            ui.add_space(14.0);
                        }
                        match desc {
                            // A single widget is vertically centred by the layout.
                            None => {
                                ui.add(egui::Label::new(RichText::new(title).color(p.text)).wrap());
                            }
                            Some(d) => {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(egui::Label::new(RichText::new(title).color(p.text)).wrap());
                                    ui.add(egui::Label::new(RichText::new(d).small().color(p.text2)).wrap());
                                });
                            }
                        }
                    },
                );
                let r = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
                let used = r.response.rect.width();
                ui.ctx().data_mut(|d| d.insert_temp(id, used));
                r.inner
            })
            .inner
        });
    ui.add_space(4.0);
    r.inner
}

/// A card that is just a container (previews, lists).
pub fn plain_card<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .corner_radius(4)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        });
    ui.add_space(4.0);
    r.inner
}

/// Section header ("Body Strong") above a group of cards.
pub fn section(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(text).text_style(strong_style()).color(p.text));
    ui.add_space(6.0);
}

/// Navigation pane item with the accent "pill" on the selected entry.
pub fn nav_item(ui: &mut Ui, p: &Pal, ic: char, label: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let painter = ui.painter();
    let fill = if selected {
        p.nav_selected
    } else if resp.hovered() {
        p.nav_hover
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 4.0, fill);
    if selected {
        let pill = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 16.0));
        painter.rect_filled(pill, 1.5, p.accent);
    }
    paint_glyph(ui, ic, pos2(rect.left() + 24.0, rect.center().y), 16.0, p.text);
    ui.painter().text(
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(14.0, FontFamily::Proportional),
        p.text,
    );
    resp
}

/// Fluent slider: thin rail, accent fill and the ringed thumb.
pub fn slider(ui: &mut Ui, p: &Pal, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click_and_drag());
    let (lo, hi) = (*range.start(), *range.end());
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width() - 20.0, 4.0));
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
            let t = ((pos.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
            let nv = lo + t * (hi - lo);
            if (nv - *value).abs() > f32::EPSILON {
                *value = nv;
                resp.mark_changed();
            }
        }
    }
    if resp.has_focus() {
        let step = (hi - lo) / 100.0;
        let d = ui.input(|i| {
            (i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp)) as i32
                - (i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown)) as i32
        });
        if d != 0 {
            *value = (*value + d as f32 * step).clamp(lo, hi);
            resp.mark_changed();
        }
    }
    let t = ((*value - lo) / (hi - lo)).clamp(0.0, 1.0);
    let painter = ui.painter();
    let enabled = ui.is_enabled();
    painter.rect_filled(rail, 2.0, p.rail);
    let mut fill = rail;
    fill.set_right(rail.left() + rail.width() * t);
    painter.rect_filled(fill, 2.0, if enabled { p.accent } else { p.text3 });
    let center = pos2(rail.left() + rail.width() * t, rail.center().y);
    painter.circle(center, 10.0, p.thumb, Stroke::new(1.0_f32, p.control_border));
    let inner = if resp.is_pointer_button_down_on() {
        5.0
    } else if resp.hovered() {
        7.0
    } else {
        6.0
    };
    painter.circle_filled(center, inner, if enabled { p.accent } else { p.text3 });
    resp
}

pub fn accent_button(ui: &mut Ui, p: &Pal, text: &str) -> Response {
    egui::Button::new(RichText::new(text).color(p.on_accent))
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(4)
        .min_size(vec2(96.0, 32.0))
        .ui(ui)
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    egui::Button::new(text).min_size(vec2(96.0, 32.0)).ui(ui)
}

/// Borderless square icon button (e.g. the mute button in the volume flyout).
pub fn icon_button(ui: &mut Ui, p: &Pal, ic: char, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, p.control_hover);
    }
    paint_glyph(ui, ic, rect.center(), 16.0, p.text);
    resp
}
