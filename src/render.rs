//! Platform-independent drawing of the tray icon and the status bar, using tiny-skia for
//! shapes and ab_glyph for text (so any TTF/OTF/variable font works, including custom ones).
#![allow(clippy::too_many_arguments)]

use crate::settings::{gradient, BarStyle, MuteStyle, Rgb, StatusBar, Tray, TrayStyle};
use ab_glyph::{point, Font, FontArc, Glyph, PxScale, ScaleFont};
use tiny_skia::{FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Stroke, Transform};

const DIM: Rgb = Rgb(140, 140, 140);
const MUTE_RED: Rgb = Rgb(232, 17, 35);

/// What the tray icon should show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayState {
    Volume {
        pct: u32,
        muted: bool,
    },
    /// No playback device / audio service stopped.
    Unavailable,
    Starting,
}

/// What the status bar should show.
#[derive(Clone, Debug, PartialEq)]
pub enum BarContent {
    Volume { pct: u32, muted: bool },
    Mute { device: String, muted: bool, pct: u32 },
    Device { index: usize, count: usize, name: String },
}

// ───────────────────────────── primitives ─────────────────────────────

fn paint(c: Rgb, alpha: f32, aa: bool) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = aa;
    p
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r <= 0.01 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32, aa: bool) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(p) = rounded_rect(x, y, w, h, r) {
        pm.fill_path(&p, &paint(c, a, aa), FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: Rgb, a: f32, aa: bool) {
    if let Some(p) = rounded_rect(x, y, w, h, r) {
        let s = Stroke { width, ..Stroke::default() };
        pm.stroke_path(&p, &paint(c, a, aa), &s, Transform::identity(), None);
    }
}

/// Arc as a polyline; angles in degrees, 0° = 12 o'clock, clockwise.
fn arc(cx: f32, cy: f32, r: f32, start: f32, sweep: f32) -> Option<Path> {
    let steps = ((sweep.abs() / 4.0).ceil() as usize).max(2);
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = (start + sweep * i as f32 / steps as f32 - 90.0).to_radians();
        let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 {
            pb.move_to(px, py)
        } else {
            pb.line_to(px, py)
        }
    }
    pb.finish()
}

fn stroke_path(pm: &mut Pixmap, p: &Path, width: f32, c: Rgb, a: f32, aa: bool, round: bool) {
    let s = Stroke { width, line_cap: if round { LineCap::Round } else { LineCap::Butt }, ..Stroke::default() };
    pm.stroke_path(p, &paint(c, a, aa), &s, Transform::identity(), None);
}

fn line(pm: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Rgb, aa: bool) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        stroke_path(pm, &p, width, c, 1.0, aa, true);
    }
}

/// Speaker glyph inside the square (x, y, s). `waves`: how many of the 3 waves are lit;
/// `show_waves`: draw unlit waves dimmed.
fn speaker(pm: &mut Pixmap, x: f32, y: f32, s: f32, c: Rgb, waves: u32, show_waves: bool, aa: bool) {
    let mut pb = PathBuilder::new();
    pb.move_to(x + 0.08 * s, y + 0.36 * s);
    pb.line_to(x + 0.28 * s, y + 0.36 * s);
    pb.line_to(x + 0.52 * s, y + 0.14 * s);
    pb.line_to(x + 0.52 * s, y + 0.86 * s);
    pb.line_to(x + 0.28 * s, y + 0.64 * s);
    pb.line_to(x + 0.08 * s, y + 0.64 * s);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint(c, 1.0, aa), FillRule::Winding, Transform::identity(), None);
    }
    if show_waves {
        let w = (0.075 * s).max(1.0);
        for i in 0..3u32 {
            let r = s * (0.14 + 0.13 * i as f32);
            if let Some(p) = arc(x + 0.52 * s, y + 0.5 * s, r, 50.0, 80.0) {
                let (col, a) = if i < waves { (c, 1.0) } else { (DIM, 0.45) };
                stroke_path(pm, &p, w, col, a, aa, true);
            }
        }
    }
}

fn cross(pm: &mut Pixmap, x: f32, y: f32, s: f32, c: Rgb, aa: bool) {
    let w = (0.09 * s).max(1.2);
    line(pm, x + 0.64 * s, y + 0.36 * s, x + 0.92 * s, y + 0.64 * s, w, c, aa);
    line(pm, x + 0.92 * s, y + 0.36 * s, x + 0.64 * s, y + 0.64 * s, w, c, aa);
}

// ───────────────────────────── text ─────────────────────────────

/// Glyphs laid out on a baseline at y = 0.
fn layout(font: &FontArc, px: f32, text: &str) -> (Vec<Glyph>, f32) {
    let sf = font.as_scaled(PxScale::from(px));
    let mut x = 0.0;
    let mut prev = None;
    let mut out = Vec::new();
    for ch in text.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            x += sf.kern(p, id);
        }
        out.push(id.with_scale_and_position(px, point(x, 0.0)));
        x += sf.h_advance(id);
        prev = Some(id);
    }
    (out, x)
}

/// Advance width and line height (ascent − descent).
pub fn measure(font: &FontArc, px: f32, text: &str) -> (f32, f32) {
    let sf = font.as_scaled(PxScale::from(px));
    (layout(font, px, text).1, sf.ascent() - sf.descent())
}

/// Tight ink bounds (x0, y0, x1, y1) relative to the pen origin/baseline.
fn ink_bounds(font: &FontArc, px: f32, text: &str) -> Option<(f32, f32, f32, f32)> {
    let (glyphs, _) = layout(font, px, text);
    let mut b: Option<(f32, f32, f32, f32)> = None;
    for g in glyphs {
        if let Some(og) = font.outline_glyph(g) {
            let r = og.px_bounds();
            b = Some(match b {
                None => (r.min.x, r.min.y, r.max.x, r.max.y),
                Some((a, c, d, e)) => (a.min(r.min.x), c.min(r.min.y), d.max(r.max.x), e.max(r.max.y)),
            });
        }
    }
    b
}

fn blend(pm: &mut Pixmap, x: i32, y: i32, c: Rgb, a: f32) {
    if x < 0 || y < 0 || x >= pm.width() as i32 || y >= pm.height() as i32 || a <= 0.0 {
        return;
    }
    let idx = (y as u32 * pm.width() + x as u32) as usize;
    let px = &mut pm.pixels_mut()[idx];
    let a = a.min(1.0);
    let inv = 1.0 - a;
    let r = c.0 as f32 * a + px.red() as f32 * inv;
    let g = c.1 as f32 * a + px.green() as f32 * inv;
    let b = c.2 as f32 * a + px.blue() as f32 * inv;
    let na = 255.0 * a + px.alpha() as f32 * inv;
    let na_u = na.round().clamp(0.0, 255.0) as u8;
    let cl = |v: f32| (v.round().clamp(0.0, 255.0) as u8).min(na_u);
    if let Some(p) = PremultipliedColorU8::from_rgba(cl(r), cl(g), cl(b), na_u) {
        *px = p;
    }
}

/// Draw text with its pen origin at (x, baseline).
fn draw_text_at(pm: &mut Pixmap, font: &FontArc, px: f32, text: &str, x: f32, baseline: f32, c: Rgb, aa: bool) {
    let (glyphs, _) = layout(font, px, text);
    for mut g in glyphs {
        g.position = point(g.position.x + x, g.position.y + baseline);
        if let Some(og) = font.outline_glyph(g) {
            let r = og.px_bounds();
            og.draw(|gx, gy, cov| {
                let cov = if aa {
                    cov
                } else if cov >= 0.5 {
                    1.0
                } else {
                    0.0
                };
                blend(pm, r.min.x as i32 + gx as i32, r.min.y as i32 + gy as i32, c, cov);
            });
        }
    }
}

/// Text vertically centred on its line box, left-aligned at `x`, inside a band starting at `top` of height `h`.
fn draw_text_line(pm: &mut Pixmap, font: &FontArc, px: f32, text: &str, x: f32, top: f32, h: f32, c: Rgb) {
    let sf = font.as_scaled(PxScale::from(px));
    let line_h = sf.ascent() - sf.descent();
    let baseline = top + (h - line_h) / 2.0 + sf.ascent();
    draw_text_at(pm, font, px, text, x.round(), baseline.round(), c, true);
}

/// Largest size at which the text's ink fits in (w × h); drawn centred on (cx, cy).
fn draw_fitted(
    pm: &mut Pixmap,
    font: &FontArc,
    text: &str,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    start_px: f32,
    c: Rgb,
    aa: bool,
) {
    let mut px = start_px.max(4.0);
    let mut bounds = ink_bounds(font, px, text);
    for _ in 0..200 {
        match bounds {
            Some((x0, y0, x1, y1)) if x1 - x0 > w || y1 - y0 > h => {
                px *= 0.96;
                bounds = ink_bounds(font, px, text);
            }
            _ => break,
        }
    }
    if let Some((x0, y0, x1, y1)) = bounds {
        let ox = cx - (x0 + x1) / 2.0;
        let oy = cy - (y0 + y1) / 2.0;
        draw_text_at(pm, font, px, text, ox.round(), oy.round(), c, aa);
    }
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

// ───────────────────────────── tray icon ─────────────────────────────

pub struct TrayInput<'a> {
    pub tray: &'a Tray,
    pub font: &'a FontArc,
    /// Automatic icon size in px (SM_CXSMICON for the taskbar's DPI).
    pub auto_size: u32,
    pub state: TrayState,
}

pub fn render_tray(inp: &TrayInput) -> Pixmap {
    let t = inp.tray;
    let (w, h) = if t.override_auto {
        (t.width.clamp(1, 256), t.height.clamp(1, 256))
    } else {
        (inp.auto_size.max(16), inp.auto_size.max(16))
    };
    let mut pm = Pixmap::new(w, h).expect("non-zero icon size");
    let (wf, hf) = (w as f32, h as f32);
    let (ox, oy) = if t.override_auto { (t.offset_x as f32, t.offset_y as f32) } else { (0.0, 0.0) };
    let aa = !t.override_auto || t.antialias;
    // Initial font size before best-fit shrinking (pt at 96 DPI when overridden).
    let start_px = if t.override_auto { t.font.size * 96.0 / 72.0 } else { hf * 1.3 };
    let font = inp.font;
    let s = wf.min(hf);
    let (bx, by) = ((wf - s) / 2.0 + ox, (hf - s) / 2.0 + oy);

    match inp.state {
        TrayState::Starting => speaker(&mut pm, bx, by, s, Rgb::SKY_BLUE, 0, false, aa),
        TrayState::Unavailable => draw_fitted(
            &mut pm,
            font,
            "X",
            wf / 2.0 + ox,
            hf / 2.0 + oy,
            wf * 0.8,
            hf * 0.8,
            start_px,
            gradient(0.0),
            aa,
        ),
        TrayState::Volume { pct, muted } => {
            if muted {
                match t.mute_style {
                    MuteStyle::Letter => draw_fitted(
                        &mut pm,
                        font,
                        "M",
                        wf / 2.0 + ox,
                        hf / 2.0 + oy,
                        wf,
                        hf,
                        start_px,
                        gradient(0.0),
                        aa,
                    ),
                    MuteStyle::SpeakerCross => {
                        speaker(&mut pm, bx, by, s, DIM, 0, false, aa);
                        cross(&mut pm, bx, by, s, MUTE_RED, aa);
                    }
                    MuteStyle::Dimmed => {
                        draw_style(&mut pm, t, font, pct, DIM, start_px, ox, oy, aa);
                        line(&mut pm, wf * 0.12, hf * 0.88, wf * 0.88, hf * 0.12, (s * 0.12).max(1.5), MUTE_RED, aa);
                    }
                }
            } else {
                let c = if t.color_gradient { gradient(pct as f32) } else { t.color };
                draw_style(&mut pm, t, font, pct, c, start_px, ox, oy, aa);
            }
        }
    }
    pm
}

#[allow(clippy::too_many_arguments)]
fn draw_style(pm: &mut Pixmap, t: &Tray, font: &FontArc, pct: u32, c: Rgb, start_px: f32, ox: f32, oy: f32, aa: bool) {
    let (wf, hf) = (pm.width() as f32, pm.height() as f32);
    let s = wf.min(hf);
    let (cx, cy) = (wf / 2.0 + ox, hf / 2.0 + oy);
    let (bx, by) = (cx - s / 2.0, cy - s / 2.0);
    let text = pct.to_string();
    match t.style {
        TrayStyle::Number => draw_fitted(pm, font, &text, cx, cy, wf, hf, start_px, c, aa),
        TrayStyle::Badge => {
            let bg = if c == DIM {
                DIM
            } else if t.color_gradient {
                c
            } else {
                t.badge_color
            };
            fill_rrect(pm, ox, oy, wf, hf, s * 0.24, bg, 1.0, aa);
            draw_fitted(pm, font, &text, cx, cy, wf * 0.84, hf * 0.62, start_px, bg.contrast_text(), aa);
        }
        TrayStyle::Ring | TrayStyle::RingNumber => {
            let number = t.style == TrayStyle::RingNumber;
            let sw = s * if number { 0.11 } else { 0.16 };
            let r = (s - sw) / 2.0;
            if let Some(p) = arc(cx, cy, r, 0.0, 360.0) {
                stroke_path(pm, &p, sw, DIM, 0.45, aa, false);
            }
            if pct > 0 {
                if let Some(p) = arc(cx, cy, r, 0.0, 360.0 * pct as f32 / 100.0) {
                    stroke_path(pm, &p, sw, c, 1.0, aa, pct < 100);
                }
            }
            if number {
                let inner = (2.0 * r - sw) * 0.80;
                draw_fitted(pm, font, &text, cx, cy, inner, inner * 0.62, start_px, c, aa);
            }
        }
        TrayStyle::Bars => {
            let gap = s * 0.06;
            let bw = (s - 4.0 * gap) / 5.0;
            let lit = if pct == 0 { 0 } else { pct.div_ceil(20) };
            for i in 0..5u32 {
                let bh = s * (0.28 + 0.18 * i as f32);
                let x = bx + i as f32 * (bw + gap);
                let (col, a) = if i < lit { (c, 1.0) } else { (DIM, 0.4) };
                fill_rrect(pm, x, by + s - bh, bw, bh, bw * 0.3, col, a, aa);
            }
        }
        TrayStyle::Speaker => {
            let waves = match pct {
                0 => 0,
                1..=33 => 1,
                34..=66 => 2,
                _ => 3,
            };
            speaker(pm, bx, by, s, c, waves, true, aa);
        }
        TrayStyle::Level => {
            let bw = s * 0.52;
            let x = cx - bw / 2.0;
            let top = by + s * 0.12;
            let bh = s * 0.86;
            let lw = (s * 0.07).max(1.0);
            fill_rrect(pm, cx - bw * 0.22, by + s * 0.02, bw * 0.44, s * 0.1, s * 0.03, c, 1.0, aa);
            stroke_rrect(pm, x + lw / 2.0, top + lw / 2.0, bw - lw, bh - lw, s * 0.08, lw, c, 1.0, aa);
            let inner = bh - lw * 2.0 - 2.0;
            let fh = inner * pct as f32 / 100.0;
            fill_rrect(pm, x + lw + 1.0, top + lw + 1.0 + inner - fh, bw - 2.0 * lw - 2.0, fh, s * 0.04, c, 1.0, aa);
        }
    }
}

/// Tooltip shown when hovering the tray icon.
pub fn tray_tooltip(device: &str, bluetooth: bool, pct: u32, muted: bool) -> String {
    format!(
        "{device}{}: {}",
        if bluetooth { " (Bluetooth)" } else { "" },
        if muted { "Muted".to_string() } else { format!("{pct}%") }
    )
}

// ───────────────────────────── status bar ─────────────────────────────

fn bar_text(content: &BarContent) -> String {
    match content {
        BarContent::Volume { pct, .. } => format!("{pct}%"),
        BarContent::Mute { device, muted, .. } => {
            format!("{}: {}", ellipsize(device, 48), if *muted { "Muted" } else { "Unmuted" })
        }
        BarContent::Device { index, count, name } => format!("({index}/{count}) {}: Active", ellipsize(name, 48)),
    }
}

fn content_pct(content: &BarContent) -> Option<u32> {
    match content {
        BarContent::Volume { pct, .. } | BarContent::Mute { pct, .. } => Some(*pct),
        BarContent::Device { .. } => None,
    }
}

fn content_muted(content: &BarContent) -> bool {
    matches!(content, BarContent::Volume { muted: true, .. } | BarContent::Mute { muted: true, .. })
}

/// Render the status bar. `scale` = monitor DPI / 96.
pub fn render_bar(sb: &StatusBar, font: &FontArc, scale: f32, content: &BarContent) -> Pixmap {
    let px = (sb.font.size * 96.0 / 72.0 * scale).max(6.0);
    let pad_w = sb.padding_w as f32 * scale;
    let pad_h = sb.padding_h as f32 * scale;
    let radius = sb.corner_radius as f32 * scale;
    let text = bar_text(content);
    let pct = content_pct(content).unwrap_or(100);
    let muted = content_muted(content);
    let fill = if sb.color_gradient && content_pct(content).is_some() { gradient(pct as f32) } else { sb.color };
    let text_c = if sb.text_gradient { gradient(pct as f32) } else { sb.text_color };
    let (tw, line_h) = measure(font, px, &text);
    let (w100, _) = measure(font, px, "100%");
    let is_volume = matches!(content, BarContent::Volume { .. });

    let new = |w: f32, h: f32| Pixmap::new(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32).unwrap();

    match sb.style {
        BarStyle::Classic => {
            // Same geometry as tb-vol-scroll: minimum width fits "100%", plus one px per volume step.
            let w = if is_volume { w100 + pct as f32 * scale + pad_w } else { tw.max(w100) + pad_w };
            let h = line_h + pad_h;
            let mut pm = new(w, h);
            let (wf, hf) = (pm.width() as f32, pm.height() as f32);
            let bg = if is_volume { fill } else { sb.color };
            fill_rrect(&mut pm, 0.0, 0.0, wf, hf, 0.0, bg, 1.0, false);
            stroke_rrect(
                &mut pm,
                1.0 * scale,
                1.0 * scale,
                wf - 2.0 * scale,
                hf - 2.0 * scale,
                0.0,
                2.0 * scale,
                Rgb::BLACK,
                1.0,
                false,
            );
            let tc = if is_volume { text_c } else { sb.text_color };
            draw_text_line(&mut pm, font, px, &text, (wf - tw) / 2.0, 0.0, hf, tc);
            pm
        }
        BarStyle::Pill => {
            let h = line_h + pad_h * 2.0;
            let w = if content_pct(content).is_some() && is_volume {
                (w100 + h * 2.5).max(140.0 * scale)
            } else {
                tw + h + pad_w * 2.0
            };
            let mut pm = new(w, h);
            let (wf, hf) = (pm.width() as f32, pm.height() as f32);
            let r = hf / 2.0;
            fill_rrect(&mut pm, 0.0, 0.0, wf, hf, r, Rgb(250, 250, 250), 0.96, true);
            if content_pct(content).is_some() {
                fill_rrect(&mut pm, 0.0, 0.0, wf, hf, r, fill, 0.30, true);
                let fw = if muted { 0.0 } else { (wf * pct as f32 / 100.0).max(if pct > 0 { hf } else { 0.0 }) };
                fill_rrect(&mut pm, 0.0, 0.0, fw, hf, r, fill, 1.0, true);
            } else {
                fill_rrect(&mut pm, 0.0, 0.0, wf, hf, r, sb.color, 0.55, true);
            }
            stroke_rrect(&mut pm, 0.5, 0.5, wf - 1.0, hf - 1.0, r, 1.0, Rgb(0, 0, 0), 0.25, true);
            let shown = if is_volume && muted { "Muted".to_string() } else { text.clone() };
            let (sw, _) = measure(font, px, &shown);
            draw_text_line(&mut pm, font, px, &shown, (wf - sw) / 2.0, 0.0, hf, text_c);
            pm
        }
        BarStyle::Flyout => {
            let fg = if sb.text_gradient { text_c } else { Rgb(240, 240, 240) };
            let h = (line_h + pad_h * 2.0).max(40.0 * scale);
            let icon = line_h.max(16.0 * scale).min(h - 8.0 * scale);
            let gap = 10.0 * scale;
            let track_w = 110.0 * scale;
            let (num_w, _) = measure(font, px, "100");
            let w = if is_volume {
                pad_w * 2.0 + 8.0 * scale + icon + gap + track_w + gap + num_w + 8.0 * scale
            } else {
                pad_w * 2.0 + 8.0 * scale + icon + gap + tw + 8.0 * scale
            };
            let mut pm = new(w, h);
            let (wf, hf) = (pm.width() as f32, pm.height() as f32);
            fill_rrect(&mut pm, 0.0, 0.0, wf, hf, radius, Rgb(44, 44, 44), 0.97, true);
            stroke_rrect(&mut pm, 0.5, 0.5, wf - 1.0, hf - 1.0, radius, 1.0, Rgb(90, 90, 90), 0.9, true);
            let mut x = pad_w + 8.0 * scale;
            let iy = (hf - icon) / 2.0;
            let waves = match (muted, pct) {
                (true, _) | (_, 0) => 0,
                (_, 1..=33) => 1,
                (_, 34..=66) => 2,
                _ => 3,
            };
            speaker(&mut pm, x, iy, icon, fg, waves, !muted, true);
            if muted {
                cross(&mut pm, x, iy, icon, MUTE_RED, true);
            }
            x += icon + gap;
            if is_volume {
                let th = 4.0 * scale;
                let ty = (hf - th) / 2.0;
                fill_rrect(&mut pm, x, ty, track_w, th, th / 2.0, Rgb(130, 130, 130), 1.0, true);
                let fw = track_w * pct as f32 / 100.0;
                let accent = if muted { DIM } else { fill };
                fill_rrect(&mut pm, x, ty, fw, th, th / 2.0, accent, 1.0, true);
                let kr = 7.0 * scale;
                let kx = x + fw;
                fill_rrect(&mut pm, kx - kr, hf / 2.0 - kr, kr * 2.0, kr * 2.0, kr, Rgb(69, 69, 69), 1.0, true);
                fill_rrect(&mut pm, kx - kr * 0.55, hf / 2.0 - kr * 0.55, kr * 1.1, kr * 1.1, kr, accent, 1.0, true);
                x += track_w + gap;
                let num = pct.to_string();
                let (nw, _) = measure(font, px, &num);
                draw_text_line(&mut pm, font, px, &num, x + (num_w - nw) / 2.0, 0.0, hf, fg);
            } else {
                draw_text_line(&mut pm, font, px, &text, x, 0.0, hf, fg);
            }
            pm
        }
        BarStyle::Minimal => {
            let fg = if sb.text_gradient { text_c } else { Rgb(245, 245, 245) };
            let line_w = 3.0 * scale;
            let shown = if is_volume && muted { "Muted".to_string() } else { text.clone() };
            let (sw, _) = measure(font, px, &shown);
            let w = sw.max(if is_volume { w100 } else { 0.0 }) + pad_w * 2.0 + 8.0 * scale;
            let h = line_h + pad_h * 2.0 + line_w;
            let mut pm = new(w, h);
            let (wf, hf) = (pm.width() as f32, pm.height() as f32);
            fill_rrect(&mut pm, 0.0, 0.0, wf, hf, radius.min(hf / 2.0), Rgb(28, 28, 28), 0.9, true);
            draw_text_line(&mut pm, font, px, &shown, (wf - sw) / 2.0, 0.0, hf - line_w, fg);
            if content_pct(content).is_some() {
                let lw_total = wf - 2.0 * pad_w - 4.0 * scale;
                let lx = (wf - lw_total) / 2.0;
                let ly = hf - pad_h - line_w;
                fill_rrect(&mut pm, lx, ly, lw_total, line_w, line_w / 2.0, Rgb(80, 80, 80), 1.0, true);
                let fw = if muted { 0.0 } else { lw_total * pct as f32 / 100.0 };
                fill_rrect(&mut pm, lx, ly, fw, line_w, line_w / 2.0, fill, 1.0, true);
            }
            pm
        }
    }
}

/// Speaker glyph as an image (used by the UI windows and as the window icon).
pub fn speaker_icon(size: u32, color: Rgb, waves: u32, muted: bool) -> Pixmap {
    let mut pm = Pixmap::new(size.max(1), size.max(1)).unwrap();
    let s = size as f32;
    speaker(&mut pm, 0.0, 0.0, s, color, if muted { 0 } else { waves }, !muted, true);
    if muted {
        cross(&mut pm, 0.0, 0.0, s, MUTE_RED, true);
    }
    pm
}

/// A line of text on a transparent background (font previews).
pub fn text_sample(font: &FontArc, px: f32, text: &str, color: Rgb) -> Pixmap {
    let (w, h) = measure(font, px, text);
    let mut pm = Pixmap::new(w.ceil().max(1.0) as u32 + 4, h.ceil().max(1.0) as u32 + 4).unwrap();
    let hf = pm.height() as f32;
    draw_text_line(&mut pm, font, px, text, 2.0, 0.0, hf, color);
    pm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::FontCache;
    use crate::settings::Settings;

    #[test]
    fn renders_every_style() {
        let mut fc = FontCache::new();
        let s = Settings::default();
        let font = fc.resolve(&s.tray.font);
        for style in TrayStyle::ALL {
            for ms in MuteStyle::ALL {
                let mut t = s.tray.clone();
                t.style = style;
                t.mute_style = ms;
                for state in [
                    TrayState::Volume { pct: 0, muted: false },
                    TrayState::Volume { pct: 57, muted: false },
                    TrayState::Volume { pct: 100, muted: true },
                    TrayState::Unavailable,
                    TrayState::Starting,
                ] {
                    let pm = render_tray(&TrayInput { tray: &t, font: &font, auto_size: 24, state });
                    assert_eq!(pm.width(), 24);
                }
            }
        }
        for style in BarStyle::ALL {
            let mut b = s.status_bar.clone();
            b.style = style;
            for c in [
                BarContent::Volume { pct: 42, muted: false },
                BarContent::Volume { pct: 0, muted: true },
                BarContent::Mute { device: "Speakers".into(), muted: true, pct: 30 },
                BarContent::Device { index: 2, count: 3, name: "Headphones".into() },
            ] {
                let pm = render_bar(&b, &font, 1.5, &c);
                assert!(pm.width() > 10 && pm.height() > 10);
            }
        }
    }
}
