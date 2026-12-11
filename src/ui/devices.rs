//! Playback devices window: a Settings-style list of outputs; pick the default one.

use super::theme::{self, icon, Pal};
use super::*;
use crate::audio::{Audio, DeviceInfo};
use crate::settings::Settings;
use crate::win;
use eframe::egui::{self, Margin, RichText};
use std::time::{Duration, Instant};

struct DevicesApp {
    audio: Option<Audio>,
    list: Vec<DeviceInfo>,
    last: Instant,
    error: Option<String>,
    pal: Pal,
    frame_no: u32,
}

pub fn run() -> eframe::Result<()> {
    win::dpi_aware();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_DEVICES)
            .with_inner_size([620.0, 420.0])
            .with_min_inner_size([460.0, 280.0])
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_DEVICES,
        opts,
        Box::new(|cc| {
            let pal = theme::setup(&cc.egui_ctx, &crate::fonts::FontCache::new(), Settings::load().ui.theme);
            let mut app = DevicesApp {
                audio: Audio::new().ok(),
                list: vec![],
                last: Instant::now(),
                error: None,
                pal,
                frame_no: 0,
            };
            app.refresh();
            Ok(Box::new(app))
        }),
    )
}

impl DevicesApp {
    fn refresh(&mut self) {
        self.list = self.audio.as_ref().map(|a| a.devices()).unwrap_or_default();
        self.last = Instant::now();
        if self.audio.is_none() {
            self.error = Some("The Windows audio service isn't available.".into());
        }
    }

    fn make_default(&mut self, id: &str) {
        if let Some(a) = &self.audio {
            self.error = a.set_default(id).err().map(|e| format!("Couldn't change the default device: {e}"));
        }
        self.refresh();
    }
}

fn device_icon(d: &DeviceInfo) -> char {
    let n = d.name.to_lowercase();
    if d.bluetooth || n.contains("headphone") || n.contains("headset") || n.contains("fone") {
        icon::HEADPHONES
    } else {
        icon::SPEAKERS
    }
}

impl eframe::App for DevicesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_no += 1;
        style_frame(self.frame_no, TITLE_DEVICES, &self.pal);
        if self.last.elapsed() > Duration::from_secs(1) {
            self.refresh();
        }
        ctx.request_repaint_after(Duration::from_millis(1000));
        let p = self.pal;
        let mut make_default = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(24, 16)))
            .show(ctx, |ui| {
                ui.label(RichText::new("Playback devices").text_style(theme::subtitle_style()).color(p.text));
                ui.label(
                    RichText::new("Choose where sound plays. The default device is used by most apps.").color(p.text2),
                );
                ui.add_space(12.0);
                if let Some(e) = &self.error {
                    ui.colored_label(egui::Color32::from_rgb(255, 99, 97), e);
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.list.is_empty() {
                        theme::card(
                            ui,
                            &p,
                            Some(icon::MUTE),
                            "No playback devices found",
                            Some("Connect speakers or headphones"),
                            |_| {},
                        );
                    }
                    for d in &self.list {
                        let mut sub = Vec::new();
                        if d.bluetooth {
                            sub.push("Bluetooth".to_string());
                        }
                        sub.push(if d.muted { "Muted".into() } else { format!("Volume {}%", d.volume) });
                        let desc = sub.join(" · ");
                        theme::card(ui, &p, Some(device_icon(d)), &d.name, Some(&desc), |ui| {
                            if d.is_default {
                                ui.label(RichText::new("Default").color(p.accent));
                                theme::glyph(ui, '\u{E73E}', 14.0, p.accent); // CheckMark
                            } else if theme::button(ui, "Set as default").clicked() {
                                make_default = Some(d.id.clone());
                            }
                        });
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.link("More sound settings").clicked() {
                            win::shell_execute(Some("open"), "control.exe", Some("mmsys.cpl,,0"));
                        }
                        ui.add_space(16.0);
                        if ui.link("Volume mixer").clicked() {
                            win::shell_execute(Some("open"), "sndvol.exe", None);
                        }
                    });
                });
            });
        if let Some(id) = make_default {
            self.make_default(&id);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
