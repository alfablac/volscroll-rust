//! Audio Playback Devices window: list active outputs and change the default one.

use super::*;
use crate::audio::{Audio, DeviceInfo};
use crate::win;
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

struct DevicesApp {
    audio: Option<Audio>,
    list: Vec<DeviceInfo>,
    selected: Option<String>,
    last: Instant,
    error: Option<String>,
    speaker: Option<egui::TextureHandle>,
}

pub fn run() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_DEVICES)
            .with_inner_size([540.0, 320.0])
            .with_min_inner_size([420.0, 220.0])
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_DEVICES,
        opts,
        Box::new(|cc| {
            install_ui_font(&cc.egui_ctx, &crate::fonts::FontCache::new());
            let audio = Audio::new().ok();
            let mut app =
                DevicesApp { audio, list: vec![], selected: None, last: Instant::now(), error: None, speaker: None };
            app.refresh();
            app.selected = app.list.iter().find(|d| d.is_default).map(|d| d.id.clone());
            Ok(Box::new(app))
        }),
    )
}

impl DevicesApp {
    fn refresh(&mut self) {
        self.list = self.audio.as_ref().map(|a| a.devices()).unwrap_or_default();
        self.last = Instant::now();
        if self.audio.is_none() {
            self.error = Some("Audio service unavailable.".into());
        }
    }

    fn make_default(&mut self, id: &str) {
        if let Some(a) = &self.audio {
            self.error = a.set_default(id).err().map(|e| format!("Could not change the default device: {e}"));
        }
        self.refresh();
    }
}

impl eframe::App for DevicesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last.elapsed() > Duration::from_secs(1) {
            self.refresh();
        }
        ctx.request_repaint_after(Duration::from_millis(1000));
        let speaker = self
            .speaker
            .get_or_insert_with(|| {
                let fg = if ctx.style().visuals.dark_mode {
                    crate::settings::Rgb(230, 230, 230)
                } else {
                    crate::settings::Rgb(40, 40, 40)
                };
                texture(ctx, "spk", &render::speaker_icon(40, fg, 3, false), false)
            })
            .clone();

        egui::TopBottomPanel::bottom("buttons").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let sel = self.selected.clone();
                let sel_is_default =
                    sel.as_ref().map(|s| self.list.iter().any(|d| &d.id == s && d.is_default)).unwrap_or(true);
                if ui.add_enabled(!sel_is_default, egui::Button::new("Make default")).clicked() {
                    if let Some(id) = sel {
                        self.make_default(&id);
                    }
                }
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Sound settings…").clicked() {
                        win::shell_execute(Some("open"), "control.exe", Some("mmsys.cpl,,0"));
                    }
                });
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(e) = &self.error {
                ui.colored_label(Color32::RED, e);
            }
            if self.list.is_empty() {
                ui.label("No active playback devices.");
                return;
            }
            let mut make_default = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for d in &self.list {
                    let selected = self.selected.as_deref() == Some(d.id.as_str());
                    let resp = egui::Frame::new()
                        .inner_margin(8.0)
                        .corner_radius(6.0)
                        .fill(if selected {
                            ui.visuals().selection.bg_fill.gamma_multiply(0.5)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.add(egui::Image::new(&speaker).fit_to_exact_size(egui::vec2(28.0, 28.0)));
                                ui.vertical(|ui| {
                                    let mut name = RichText::new(&d.name).strong();
                                    if d.is_default {
                                        name = name.color(ui.visuals().hyperlink_color);
                                    }
                                    ui.label(name);
                                    let mut sub = vec![];
                                    if d.is_default {
                                        sub.push("Default device".to_string());
                                    }
                                    if d.bluetooth {
                                        sub.push("Bluetooth".into());
                                    }
                                    sub.push(if d.muted { "Muted".into() } else { format!("Volume {}%", d.volume) });
                                    ui.label(RichText::new(sub.join(" · ")).weak());
                                });
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        self.selected = Some(d.id.clone());
                    }
                    if resp.double_clicked() {
                        make_default = Some(d.id.clone());
                    }
                }
            });
            if let Some(id) = make_default {
                self.make_default(&id);
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
