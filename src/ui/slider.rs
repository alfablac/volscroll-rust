//! Volume flyout, modelled on the Windows 11 quick-settings volume row: mute button,
//! slider, value, and a chevron to pick the output device. Closes when it loses focus.

use super::theme::{self, icon, Pal};
use super::*;
use crate::audio::{Audio, Endpoint};
use crate::settings::{gradient, Settings};
use crate::taskbar::{self, Edge};
use crate::win;
use eframe::egui::{self, pos2, vec2, Color32, Margin, RichText, Stroke};
use std::time::{Duration, Instant};

const W: f32 = 360.0;
const H: f32 = 108.0;

struct SliderApp {
    audio: Option<Audio>,
    ep: Option<Endpoint>,
    last_check: Instant,
    vol: f32,
    muted: bool,
    peak: f32,
    had_focus: bool,
    frames: u32,
    scroll_acc: f32,
    pal: Pal,
}

/// Target position (physical px) next to the notification area, like the Windows flyouts.
fn target_position(scale: f32) -> (f32, f32) {
    let (edge, work, _) = taskbar::primary();
    let (w, h, m) = (W * scale, H * scale, 12.0 * scale);
    match edge {
        Edge::Left => (work.left as f32 + m, work.bottom as f32 - h - m),
        Edge::Top => (work.right as f32 - w - m, work.top as f32 + m),
        _ => (work.right as f32 - w - m, work.bottom as f32 - h - m),
    }
}

pub fn run() -> eframe::Result<()> {
    win::dpi_aware();
    let scale = taskbar::primary().2 as f32 / 96.0;
    let (x, y) = target_position(scale);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_SLIDER)
            .with_inner_size([W, H])
            .with_position([x / scale, y / scale])
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        TITLE_SLIDER,
        opts,
        Box::new(|cc| {
            let pal = theme::setup(&cc.egui_ctx, &crate::fonts::FontCache::new(), Settings::load().ui.theme);
            let mut app = SliderApp {
                audio: Audio::new().ok(),
                ep: None,
                last_check: Instant::now() - Duration::from_secs(10),
                vol: 0.0,
                muted: false,
                peak: 0.0,
                had_focus: false,
                frames: 0,
                scroll_acc: 0.0,
                pal,
            };
            app.check_device();
            Ok(Box::new(app))
        }),
    )
}

impl SliderApp {
    /// Follow default-device changes.
    fn check_device(&mut self) {
        self.last_check = Instant::now();
        let Some(a) = &self.audio else { return };
        let id = a.default_id();
        if id.as_deref() != self.ep.as_ref().map(|e| e.id.as_str()) {
            self.ep = a.default_endpoint();
        }
    }

    fn set_volume(&mut self, v: f32) {
        let Some(ep) = &self.ep else { return };
        let v = v.clamp(0.0, 100.0).round();
        ep.set_volume(v as u32);
        if v == 0.0 && !ep.is_muted() {
            ep.set_mute(true);
        } else if v > 0.0 && ep.is_muted() {
            ep.set_mute(false);
        }
    }
}

impl eframe::App for SliderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        if self.frames == 2 {
            // Correct the position with the real scale factor, round the corners and take focus.
            let ppp = ctx.pixels_per_point();
            let (x, y) = target_position(ppp);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(x / ppp, y / ppp)));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            win::style_window(TITLE_SLIDER, self.pal.dark, self.pal.bg_rgb);
        }
        // Close when focus moves elsewhere (including a second click on the tray icon) or on Escape.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
        if focused {
            self.had_focus = true;
        } else if self.had_focus {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.frames.is_multiple_of(30) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.last_check.elapsed() > Duration::from_millis(500) {
            self.check_device();
        }
        ctx.request_repaint_after(Duration::from_millis(16));

        if let Some(ep) = &self.ep {
            self.vol = ep.get_volume_scalar() * 100.0;
            self.muted = ep.is_muted();
        }
        let raw = if self.muted { 0.0 } else { self.ep.as_ref().map(|e| e.peak()).unwrap_or(0.0) };
        self.peak = if raw > self.peak { raw } else { (self.peak - 0.025).max(raw) };

        let p = self.pal;
        let frame = egui::Frame::new()
            .fill(p.popup)
            .stroke(Stroke::new(1.0_f32, p.control_border))
            .inner_margin(Margin { left: 16, right: 12, top: 14, bottom: 12 });
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let name = match &self.ep {
                Some(ep) => format!("{}{}", ep.name, if ep.bluetooth { " (Bluetooth)" } else { "" }),
                None => "No playback device".into(),
            };
            ui.add(egui::Label::new(RichText::new(name).small().color(p.text2)).truncate());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let ic = if self.muted || self.vol < 0.5 {
                    icon::MUTE
                } else if self.vol < 34.0 {
                    icon::VOLUME1
                } else if self.vol < 67.0 {
                    icon::VOLUME2
                } else {
                    icon::VOLUME3
                };
                let mute_btn =
                    theme::icon_button(ui, &p, ic, 36.0).on_hover_text(if self.muted { "Unmute" } else { "Mute" });
                if mute_btn.clicked() {
                    if let Some(ep) = &self.ep {
                        ep.set_mute(!self.muted);
                    }
                }
                let mut v = self.vol;
                let slider_w = ui.available_width() - 36.0 - 44.0 - 12.0;
                let r = theme::slider(ui, &p, &mut v, 0.0..=100.0, slider_w);
                if r.changed() {
                    self.set_volume(v);
                }
                ui.add_sized(
                    vec2(36.0, 32.0),
                    egui::Label::new(RichText::new(format!("{:.0}", self.vol)).color(p.text)),
                );
                if theme::icon_button(ui, &p, icon::CHEVRON_RIGHT, 36.0)
                    .on_hover_text("Choose a sound output")
                    .clicked()
                {
                    open_window("devices");
                }
            });
            // Wheel anywhere over the flyout adjusts by 2%.
            let dy = ctx.input(|i| i.raw_scroll_delta.y);
            if dy != 0.0 {
                self.scroll_acc += dy;
                let notches = (self.scroll_acc / 50.0).trunc();
                if notches != 0.0 {
                    self.scroll_acc -= notches * 50.0;
                    self.set_volume(self.vol.round() + notches * 2.0);
                }
            }
            // Output level meter under the slider.
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 1.5, p.control_border);
            let level = (self.peak * self.vol / 100.0).clamp(0.0, 1.0);
            if level > 0.0 {
                let mut r = rect;
                r.set_width(rect.width() * level);
                let col = if level > 0.85 {
                    rgb_to_color32(gradient(100.0 - level * 100.0))
                } else {
                    p.accent.gamma_multiply(0.8)
                };
                painter.rect_filled(r, 1.5, col);
            }
            let _ = Color32::TRANSPARENT;
        });
    }
}
