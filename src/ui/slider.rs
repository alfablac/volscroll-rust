//! Volume Slider Control: a small always-on-top popup near the tray with a slider,
//! mute button and peak meter. Closes when it loses focus or on Escape.

use super::*;
use crate::audio::{Audio, Endpoint};
use crate::settings::gradient;
use crate::taskbar::{self, Edge};
use crate::win::wide;
use eframe::egui::{self, vec2, Color32, RichText, Stroke};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

const W: f32 = 340.0;
const H: f32 = 104.0;

struct SliderApp {
    audio: Option<Audio>,
    ep: Option<Endpoint>,
    meter: Option<IAudioMeterInformation>,
    last_check: Instant,
    vol: f32,
    muted: bool,
    peak: f32,
    hold: f32,
    hold_at: Instant,
    had_focus: bool,
    frames: u32,
    scroll_acc: f32,
    icons: Option<[egui::TextureHandle; 2]>,
}

/// Target position (physical px) next to the tray, like tb-vol-scroll.
fn target_position(scale: f32) -> (f32, f32) {
    let (edge, work, _) = taskbar::primary();
    let (w, h, m) = (W * scale, H * scale, 10.0 * scale);
    match edge {
        Edge::Left => (work.left as f32 + m, work.bottom as f32 - h - m),
        Edge::Top => (work.right as f32 - w - m, work.top as f32 + m),
        _ => (work.right as f32 - w - m, work.bottom as f32 - h - m),
    }
}

pub fn run() -> eframe::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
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
            install_ui_font(&cc.egui_ctx, &crate::fonts::FontCache::new());
            let mut app = SliderApp {
                audio: Audio::new().ok(),
                ep: None,
                meter: None,
                last_check: Instant::now() - Duration::from_secs(10),
                vol: 0.0,
                muted: false,
                peak: 0.0,
                hold: 0.0,
                hold_at: Instant::now(),
                had_focus: false,
                frames: 0,
                scroll_acc: 0.0,
                icons: None,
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
            self.meter = self.ep.as_ref().and_then(|e| e.meter());
        }
    }

    fn set_volume(&mut self, v: f32) {
        let Some(ep) = &self.ep else { return };
        let v = v.clamp(0.0, 100.0);
        ep.set_volume(v.round() as u32);
        if v.round() == 0.0 && !ep.is_muted() {
            ep.set_mute(true);
        } else if v.round() > 0.0 && ep.is_muted() {
            ep.set_mute(false);
        }
    }
}

impl eframe::App for SliderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        if self.frames == 2 {
            // Correct the position with the real scale factor, round the corners (Win11) and focus.
            let ppp = ctx.pixels_per_point();
            let (x, y) = target_position(ppp);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x / ppp, y / ppp)));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            let t = wide(TITLE_SLIDER);
            unsafe {
                if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(t.as_ptr())) {
                    let pref = DWMWCP_ROUND;
                    let _ = DwmSetWindowAttribute(
                        h,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        &pref as *const _ as *const _,
                        std::mem::size_of_val(&pref) as u32,
                    );
                }
            }
        }
        // Close when focus is lost (click elsewhere / on the tray icon again) or on Escape.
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
        let raw_peak = if self.muted {
            0.0
        } else {
            self.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0)
        };
        // Smooth decay + peak hold, like a mixer meter.
        self.peak = if raw_peak > self.peak { raw_peak } else { (self.peak - 0.02).max(raw_peak) };
        if raw_peak >= self.hold || self.hold_at.elapsed() > Duration::from_millis(1200) {
            self.hold = raw_peak;
            self.hold_at = Instant::now();
        }

        let dark = ctx.style().visuals.dark_mode;
        let icons = self
            .icons
            .get_or_insert_with(|| {
                let fg = if dark { crate::settings::Rgb(235, 235, 235) } else { crate::settings::Rgb(30, 30, 30) };
                [
                    texture(ctx, "spk_on", &render::speaker_icon(64, fg, 3, false), false),
                    texture(ctx, "spk_off", &render::speaker_icon(64, fg, 0, true), false),
                ]
            })
            .clone();

        let frame = egui::Frame::new()
            .fill(if dark { Color32::from_rgb(40, 40, 40) } else { Color32::from_rgb(249, 249, 249) })
            .stroke(Stroke::new(1.0_f32, if dark { Color32::from_gray(70) } else { Color32::from_gray(200) }))
            .inner_margin(14.0);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let name = match &self.ep {
                Some(ep) => format!("{}{}", ep.name, if ep.bluetooth { " (Bluetooth)" } else { "" }),
                None => "No playback device".into(),
            };
            ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let icon = if self.muted { &icons[1] } else { &icons[0] };
                let btn = egui::Button::image(egui::Image::new(icon).fit_to_exact_size(vec2(22.0, 22.0))).frame(false);
                if ui.add(btn).on_hover_text(if self.muted { "Unmute" } else { "Mute" }).clicked() {
                    if let Some(ep) = &self.ep {
                        ep.set_mute(!self.muted);
                    }
                }
                ui.spacing_mut().slider_width = W - 28.0 - 22.0 - 70.0;
                let mut v = self.vol;
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=100.0).show_value(false));
                if r.changed() {
                    self.set_volume(v);
                }
                ui.label(
                    RichText::new(if self.muted { "Muted".to_string() } else { format!("{:.0}%", self.vol) })
                        .size(15.0),
                );
            });
            // Wheel anywhere over the popup adjusts by 2%.
            let dy = ctx.input(|i| i.raw_scroll_delta.y);
            if dy != 0.0 {
                self.scroll_acc += dy;
                let notches = (self.scroll_acc / 50.0).trunc();
                if notches != 0.0 {
                    self.scroll_acc -= notches * 50.0;
                    self.set_volume(self.vol.round() + notches * 2.0);
                }
            }
            ui.add_space(8.0);
            // Peak meter.
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 3.0, if dark { Color32::from_gray(70) } else { Color32::from_gray(210) });
            let level = (self.peak * self.vol / 100.0).clamp(0.0, 1.0);
            if level > 0.0 {
                let mut r = rect;
                r.set_width(rect.width() * level);
                p.rect_filled(r, 3.0, rgb_to_color32(gradient(100.0 - level * 100.0)));
            }
            let hold = (self.hold * self.vol / 100.0).clamp(0.0, 1.0);
            if hold > 0.01 {
                let x = rect.left() + rect.width() * hold;
                p.line_segment(
                    [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                    Stroke::new(2.0_f32, Color32::from_gray(150)),
                );
            }
        });
    }
}
