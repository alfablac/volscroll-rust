//! Configuration window: Behavior, Status bar and Tray icon tabs with live previews,
//! plus a font picker that supports installed and custom font files.

use super::*;
use crate::autostart;
use crate::fonts::{self, FontCache};
use crate::render::{BarContent, TrayInput, TrayState};
use crate::settings::{weight_name, BarStyle, FontSpec, MuteStyle, Settings, TrayStyle};
use crate::win;
use eframe::egui::{self, vec2, Color32, RichText};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Behavior,
    StatusBar,
    Tray,
    About,
}

#[derive(PartialEq, Clone, Copy)]
enum FontTarget {
    Bar,
    Tray,
}

struct FontDialog {
    target: FontTarget,
    spec: FontSpec,
    filter: String,
    error: Option<String>,
}

struct ConfigApp {
    s: Settings,
    saved: Settings,
    autostart: bool,
    autostart_saved: bool,
    fonts: FontCache,
    families: Vec<String>,
    tab: Tab,
    preview_pct: u32,
    preview_muted: bool,
    preview_message: bool,
    font_dialog: Option<FontDialog>,
    status: Option<(String, bool)>,
}

pub fn run() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_CONFIG)
            .with_inner_size([620.0, 600.0])
            .with_min_inner_size([520.0, 420.0])
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_CONFIG,
        opts,
        Box::new(|cc| {
            let fonts = FontCache::new();
            install_ui_font(&cc.egui_ctx, &fonts);
            let s = Settings::load();
            let autostart = autostart::is_enabled();
            Ok(Box::new(ConfigApp {
                saved: s.clone(),
                s,
                autostart,
                autostart_saved: autostart,
                families: fonts.families(),
                fonts,
                tab: Tab::Behavior,
                preview_pct: 42,
                preview_muted: false,
                preview_message: false,
                font_dialog: None,
                status: None,
            }))
        }),
    )
}

fn color_row(ui: &mut egui::Ui, label: &str, color: &mut crate::settings::Rgb, gradient: Option<&mut bool>) {
    ui.label(label);
    ui.horizontal(|ui| {
        let grad_on = gradient.as_ref().map(|g| **g).unwrap_or(false);
        ui.add_enabled_ui(!grad_on, |ui| {
            let mut a = rgb_to_arr(*color);
            if ui.color_edit_button_srgb(&mut a).changed() {
                *color = arr_to_rgb(a);
            }
            ui.label(RichText::new(color.to_hex()).monospace().weak());
        });
        if let Some(g) = gradient {
            ui.checkbox(g, "Gradient (red → green by volume)");
        }
    });
    ui.end_row();
}

impl ConfigApp {
    fn save(&mut self) -> bool {
        match self.s.save() {
            Ok(()) => {
                if self.autostart != self.autostart_saved {
                    if let Err(e) = autostart::set_enabled(self.autostart) {
                        self.status = Some((format!("Could not change startup setting: {e}"), true));
                        return false;
                    }
                    self.autostart_saved = self.autostart;
                }
                self.saved = self.s.clone();
                win::notify_main(win::MSG_RELOAD);
                self.status = Some(("Settings applied.".into(), false));
                true
            }
            Err(e) => {
                self.status = Some((format!("Could not save settings: {e}"), true));
                false
            }
        }
    }

    fn font_row(&mut self, ui: &mut egui::Ui, target: FontTarget) {
        let spec = match target {
            FontTarget::Bar => &self.s.status_bar.font,
            FontTarget::Tray => &self.s.tray.font,
        };
        ui.label("Font:");
        ui.horizontal(|ui| {
            ui.label(RichText::new(spec.describe()).strong());
            if ui.button("Select…").clicked() {
                self.font_dialog = Some(FontDialog { target, spec: spec.clone(), filter: String::new(), error: None });
            }
        });
        ui.end_row();
    }

    fn behavior_tab(&mut self, ui: &mut egui::Ui) {
        let b = &mut self.s.behavior;
        ui.heading("General");
        egui::Grid::new("general").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Normal volume scroll step:");
            ui.add(egui::DragValue::new(&mut b.normal_step).range(1..=100).suffix(" %"));
            ui.end_row();
            ui.label("Precise volume scroll step:");
            ui.add(egui::DragValue::new(&mut b.precise_step).range(1..=100).suffix(" %"));
            ui.end_row();
            ui.label("Precise volume scroll threshold:")
                .on_hover_text("Below this volume the precise step is used automatically.");
            ui.add(egui::DragValue::new(&mut b.precise_threshold).range(0..=100).suffix(" %"));
            ui.end_row();
        });
        ui.checkbox(&mut b.invert_scroll, "Invert scrolling direction for scroll actions");
        ui.checkbox(
            &mut b.ignore_taskbar_visibility,
            "Always handle scroll actions regardless of the taskbar being visible or not",
        );
        ui.checkbox(&mut b.consume_wheel, "Block the wheel event from reaching the taskbar");
        ui.add_space(10.0);

        ui.heading("Hotkeys");
        ui.checkbox(&mut b.ctrl_mute, "Mute and unmute active audio playback device when holding down the CTRL key");
        ui.checkbox(&mut b.alt_precise, "Manually activate precise volume scroll mode when holding down the ALT key");
        ui.checkbox(
            &mut b.shift_device,
            "Switch between available audio playback devices when holding down the SHIFT key",
        );
        ui.add_enabled(
            b.shift_device,
            egui::Checkbox::new(&mut b.device_switch_wrap, "Wrap around after the last device"),
        );
        ui.add_space(10.0);

        ui.heading("Status bar");
        ui.checkbox(&mut b.show_status_bar, "Display the status bar while performing a scroll action");
        ui.horizontal(|ui| {
            ui.label("Auto-hide status bar after:");
            ui.add(egui::DragValue::new(&mut b.auto_hide_ms).range(100..=10_000).speed(10).suffix(" ms"));
        });
        ui.add_space(10.0);

        ui.heading("Misc.");
        ui.checkbox(&mut self.autostart, "Start with Windows");
        ui.checkbox(&mut b.request_admin, "Request Administrator permissions on startup")
            .on_hover_text("Needed for scrolling to work while an elevated window has focus.");
    }

    fn preview_controls(&mut self, ui: &mut egui::Ui, message: bool) {
        ui.horizontal(|ui| {
            ui.label("Preview volume:");
            ui.add(egui::Slider::new(&mut self.preview_pct, 0..=100).suffix(" %"));
            ui.checkbox(&mut self.preview_muted, "Muted");
            if message {
                ui.checkbox(&mut self.preview_message, "Device message");
            }
        });
    }

    fn status_bar_tab(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("bar").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Style:");
            egui::ComboBox::from_id_salt("bar_style").selected_text(self.s.status_bar.style.label()).show_ui(
                ui,
                |ui| {
                    for st in BarStyle::ALL {
                        ui.selectable_value(&mut self.s.status_bar.style, st, st.label());
                    }
                },
            );
            ui.end_row();
            self.font_row(ui, FontTarget::Bar);
            let sb = &mut self.s.status_bar;
            color_row(ui, "Status bar color:", &mut sb.color, Some(&mut sb.color_gradient));
            color_row(ui, "Status bar text color:", &mut sb.text_color, Some(&mut sb.text_gradient));
            ui.label("Status bar opacity:");
            let mut op = (sb.opacity * 100.0).round() as u32;
            if ui.add(egui::Slider::new(&mut op, 10..=100).suffix(" %")).changed() {
                sb.opacity = op as f32 / 100.0;
            }
            ui.end_row();
            ui.label("Status bar padding:");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut sb.padding_w).range(0..=100).prefix("w "));
                ui.add(egui::DragValue::new(&mut sb.padding_h).range(0..=100).prefix("h "));
                ui.label("px");
            });
            ui.end_row();
            ui.label("Corner radius:");
            ui.add_enabled(
                sb.style != BarStyle::Classic,
                egui::DragValue::new(&mut sb.corner_radius).range(0..=40).suffix(" px"),
            );
            ui.end_row();
        });
        if matches!(self.s.status_bar.style, BarStyle::Flyout | BarStyle::Minimal) {
            ui.label(
                RichText::new("Flyout and Minimal use light text on a dark background unless text gradient is on.")
                    .weak()
                    .small(),
            );
        }
        ui.separator();
        self.preview_controls(ui, true);
        let ppp = ui.ctx().pixels_per_point();
        let content = if self.preview_message {
            BarContent::Device { index: 2, count: 3, name: "Speakers (Realtek Audio)".into() }
        } else {
            BarContent::Volume { pct: self.preview_pct, muted: self.preview_muted }
        };
        let font = self.fonts.resolve(&self.s.status_bar.font);
        let pm = render::render_bar(&self.s.status_bar, &font, ppp, &content);
        let tex = texture(ui.ctx(), "bar_preview", &pm, true);
        let size = vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp);
        for bg in [Color32::from_rgb(32, 32, 32), Color32::from_rgb(243, 243, 243)] {
            egui::Frame::new().fill(bg).inner_margin(16.0).corner_radius(6.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Image::new(&tex)
                        .fit_to_exact_size(size)
                        .tint(Color32::from_white_alpha((self.s.status_bar.opacity * 255.0) as u8)),
                );
            });
        }
    }

    fn tray_tab(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("tray").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Style:");
            egui::ComboBox::from_id_salt("tray_style").selected_text(self.s.tray.style.label()).show_ui(ui, |ui| {
                for st in TrayStyle::ALL {
                    ui.selectable_value(&mut self.s.tray.style, st, st.label());
                }
            });
            ui.end_row();
            ui.label("When muted:");
            egui::ComboBox::from_id_salt("mute_style").selected_text(self.s.tray.mute_style.label()).show_ui(
                ui,
                |ui| {
                    for st in MuteStyle::ALL {
                        ui.selectable_value(&mut self.s.tray.mute_style, st, st.label());
                    }
                },
            );
            ui.end_row();
            self.font_row(ui, FontTarget::Tray);
            let t = &mut self.s.tray;
            color_row(ui, "Tray icon color:", &mut t.color, Some(&mut t.color_gradient));
            if t.style == TrayStyle::Badge && !t.color_gradient {
                color_row(ui, "Badge color:", &mut t.badge_color, None);
            }
        });
        ui.add_space(6.0);
        let t = &mut self.s.tray;
        ui.checkbox(&mut t.override_auto, "Override the automatic tray icon settings");
        ui.add_enabled_ui(t.override_auto, |ui| {
            egui::Grid::new("tray_override").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                ui.label("Tray icon size:");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut t.width).range(1..=256));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut t.height).range(1..=256));
                    ui.label("px (width × height)");
                });
                ui.end_row();
                ui.label("Tray icon alignment:");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut t.offset_x).range(-64..=64).prefix("x "));
                    ui.add(egui::DragValue::new(&mut t.offset_y).range(-64..=64).prefix("y "));
                    ui.label("px");
                });
                ui.end_row();
                ui.label("Tray icon hinting:");
                ui.checkbox(&mut t.antialias, "Anti-aliased (off = crisp 1-bit edges)");
                ui.end_row();
            });
        });
        ui.separator();
        self.preview_controls(ui, false);
        let font = self.fonts.resolve(&self.s.tray.font);
        let state = TrayState::Volume { pct: self.preview_pct, muted: self.preview_muted };
        let ppp = ui.ctx().pixels_per_point();
        for (i, bg) in [Color32::from_rgb(32, 32, 32), Color32::from_rgb(243, 243, 243)].into_iter().enumerate() {
            egui::Frame::new().fill(bg).inner_margin(12.0).corner_radius(6.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    for size in [16u32, 20, 24, 32] {
                        let pm =
                            render::render_tray(&TrayInput { tray: &self.s.tray, font: &font, auto_size: size, state });
                        let tex = texture(ui.ctx(), &format!("tray{i}_{size}"), &pm, true);
                        ui.add(
                            egui::Image::new(&tex)
                                .fit_to_exact_size(vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp)),
                        );
                        ui.add_space(12.0);
                    }
                    ui.add_space(12.0);
                    let pm = render::render_tray(&TrayInput { tray: &self.s.tray, font: &font, auto_size: 24, state });
                    let tex = texture(ui.ctx(), &format!("tray{i}_zoom"), &pm, true);
                    ui.add(
                        egui::Image::new(&tex)
                            .fit_to_exact_size(vec2(pm.width() as f32 * 3.0, pm.height() as f32 * 3.0)),
                    )
                    .on_hover_text("24 px icon, zoomed ×3");
                });
            });
        }
    }

    fn about_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("volscroll {}", crate::update::CURRENT));
        ui.label("Scroll over the taskbar to change the system volume.");
        ui.label("A Rust port of tb-vol-scroll by dvingerh.");
        ui.hyperlink_to("github.com/alfablac/volscroll-rust", "https://github.com/alfablac/volscroll-rust");
        ui.hyperlink_to("Original project: tb-vol-scroll", "https://github.com/dvingerh/tb-vol-scroll");
        ui.add_space(8.0);
        ui.label(RichText::new("Settings file:").strong());
        let path = crate::settings::config_path();
        ui.horizontal(|ui| {
            ui.label(RichText::new(path.display().to_string()).monospace());
            if ui.small_button("Open folder").clicked() {
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                    win::open(&d.to_string_lossy());
                }
            }
        });
        ui.label(RichText::new("Custom fonts folder:").strong());
        let fd = crate::settings::fonts_dir();
        ui.horizontal(|ui| {
            ui.label(RichText::new(fd.display().to_string()).monospace());
            if ui.small_button("Open folder").clicked() {
                let _ = std::fs::create_dir_all(&fd);
                win::open(&fd.to_string_lossy());
            }
        });
        ui.label(RichText::new("Put .ttf/.otf files there (or use \"Load font file…\" in the font picker).").weak());
    }

    fn font_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.font_dialog.take() else { return };
        let mut open = true;
        let mut done: Option<bool> = None;
        egui::Window::new("Select font")
            .collapsible(false)
            .resizable(true)
            .default_size([440.0, 460.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Search:");
                    ui.text_edit_singleline(&mut d.filter);
                });
                let f = d.filter.to_lowercase();
                let list: Vec<&String> =
                    self.families.iter().filter(|n| f.is_empty() || n.to_lowercase().contains(&f)).collect();
                let row_h = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                egui::ScrollArea::vertical().max_height(200.0).auto_shrink([false, false]).show_rows(
                    ui,
                    row_h,
                    list.len(),
                    |ui, range| {
                        for name in &list[range] {
                            let selected = d.spec.file.is_none() && d.spec.family == **name;
                            if ui.selectable_label(selected, name.as_str()).clicked() {
                                d.spec.family = (*name).clone();
                                d.spec.file = None;
                            }
                        }
                    },
                );
                ui.separator();
                egui::Grid::new("font_opts").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Weight:");
                    egui::ComboBox::from_id_salt("weight")
                        .selected_text(format!("{} ({})", weight_name(d.spec.weight), d.spec.weight))
                        .show_ui(ui, |ui| {
                            for w in (100..=900).step_by(100) {
                                ui.selectable_value(&mut d.spec.weight, w, format!("{} ({w})", weight_name(w)));
                            }
                        });
                    ui.end_row();
                    ui.label("Size:");
                    ui.add(egui::DragValue::new(&mut d.spec.size).range(4.0..=200.0).speed(0.25).suffix(" pt"));
                    ui.end_row();
                    ui.label("Style:");
                    ui.checkbox(&mut d.spec.italic, "Italic");
                    ui.end_row();
                    ui.label("Custom file:");
                    ui.horizontal(|ui| {
                        if ui.button("Load font file…").clicked() {
                            if let Some(p) = win::pick_font_file() {
                                match fonts::import_font_file(&p) {
                                    Ok(dst) => {
                                        let fams = FontCache::families_in_file(&dst);
                                        d.spec.family = fams.first().cloned().unwrap_or_else(|| d.spec.family.clone());
                                        d.spec.file = Some(dst.to_string_lossy().into_owned());
                                        d.error = None;
                                    }
                                    Err(e) => d.error = Some(format!("Could not import font: {e}")),
                                }
                            }
                        }
                        if d.spec.file.is_some() && ui.button("Use system font").clicked() {
                            d.spec.file = None;
                        }
                    });
                    ui.end_row();
                });
                if let Some(f) = &d.spec.file {
                    ui.label(RichText::new(f).monospace().weak().small());
                }
                if let Some(e) = &d.error {
                    ui.colored_label(Color32::RED, e);
                }
                ui.label("Preview:");
                let font = self.fonts.resolve(&d.spec);
                let ppp = ctx.pixels_per_point();
                let px = (d.spec.size * 96.0 / 72.0 * ppp).min(72.0 * ppp);
                let fg = if ui.visuals().dark_mode { crate::settings::Rgb::WHITE } else { crate::settings::Rgb::BLACK };
                for (i, line) in ["ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklm 1234567890 %"].iter().enumerate() {
                    let pm = render::text_sample(&font, px, line, fg);
                    let tex = texture(ctx, &format!("font_preview{i}"), &pm, true);
                    egui::ScrollArea::horizontal().id_salt(format!("fp{i}")).show(ui, |ui| {
                        ui.add(
                            egui::Image::new(&tex)
                                .fit_to_exact_size(vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp)),
                        );
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                });
            });
        match (open, done) {
            (_, Some(true)) => {
                match d.target {
                    FontTarget::Bar => self.s.status_bar.font = d.spec,
                    FontTarget::Tray => self.s.tray.font = d.spec,
                }
                // Refresh the family list in case a new font was imported.
                self.fonts = FontCache::new();
                self.families = self.fonts.families();
            }
            (false, _) | (_, Some(false)) => {}
            _ => self.font_dialog = Some(d),
        }
    }
}

impl eframe::App for ConfigApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::bottom("buttons").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Restore defaults").clicked() {
                    self.s = Settings::default();
                }
                if let Some((msg, err)) = &self.status {
                    if *err {
                        ui.colored_label(Color32::RED, msg);
                    } else {
                        ui.label(RichText::new(msg).weak());
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dirty = self.s != self.saved || self.autostart != self.autostart_saved;
                    if ui.button("Cancel").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.add_enabled(dirty, egui::Button::new("Apply")).clicked() {
                        self.save();
                    }
                    if ui.button(RichText::new("Save").strong()).clicked() && self.save() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Behavior, "Behavior");
                ui.selectable_value(&mut self.tab, Tab::StatusBar, "Status bar");
                ui.selectable_value(&mut self.tab, Tab::Tray, "Tray icon");
                ui.selectable_value(&mut self.tab, Tab::About, "About");
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                Tab::Behavior => self.behavior_tab(ui),
                Tab::StatusBar => self.status_bar_tab(ui),
                Tab::Tray => self.tray_tab(ui),
                Tab::About => self.about_tab(ui),
            });
        });
        self.font_dialog(ctx);
    }
}
