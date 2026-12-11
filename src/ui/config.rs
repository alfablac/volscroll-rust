//! Settings window, laid out like the Windows 11 Settings app: navigation pane on the left,
//! pages of setting cards on the right. Changes apply immediately (no Save button).

use super::theme::{self, icon, Pal};
use super::*;
use crate::autostart;
use crate::fonts::{self, FontCache};
use crate::render::{BarContent, TrayInput, TrayState};
use crate::settings::{weight_name, BarStyle, FontSpec, MuteStyle, Rgb, Settings, Theme, TrayStyle};
use crate::win;
use eframe::egui::{self, vec2, Color32, Margin, RichText};
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Behavior,
    StatusBar,
    Tray,
    About,
}

impl Page {
    const ALL: [Page; 4] = [Page::Behavior, Page::StatusBar, Page::Tray, Page::About];
    fn title(self) -> &'static str {
        match self {
            Page::Behavior => "Behavior",
            Page::StatusBar => "Status bar",
            Page::Tray => "Tray icon",
            Page::About => "About",
        }
    }
    fn icon(self) -> char {
        match self {
            Page::Behavior => icon::MOUSE,
            Page::StatusBar => icon::MONITOR,
            Page::Tray => icon::PERSONALIZE,
            Page::About => icon::INFO,
        }
    }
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
    dirty_since: Option<Instant>,
    autostart: bool,
    fonts: FontCache,
    families: Vec<String>,
    page: Page,
    preview_pct: f32,
    preview_muted: bool,
    preview_message: bool,
    font_dialog: Option<FontDialog>,
    error: Option<String>,
    pal: Pal,
    frame_no: u32,
    logo: Option<egui::TextureHandle>,
}

pub fn run() -> eframe::Result<()> {
    win::dpi_aware();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_CONFIG)
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([720.0, 480.0])
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_CONFIG,
        opts,
        Box::new(|cc| {
            let fonts = FontCache::new();
            let s = Settings::load();
            let pal = theme::setup(&cc.egui_ctx, &fonts, s.ui.theme);
            Ok(Box::new(ConfigApp {
                saved: s.clone(),
                s,
                dirty_since: None,
                autostart: autostart::is_enabled(),
                families: fonts.families(),
                fonts,
                page: Page::Behavior,
                preview_pct: 42.0,
                preview_muted: false,
                preview_message: false,
                font_dialog: None,
                error: None,
                pal,
                frame_no: 0,
                logo: None,
            }))
        }),
    )
}

fn drag_u32(ui: &mut egui::Ui, v: &mut u32, range: std::ops::RangeInclusive<u32>, suffix: &str) {
    ui.add(egui::DragValue::new(v).range(range).suffix(suffix).speed(0.2));
}

fn color_button(ui: &mut egui::Ui, color: &mut Rgb) {
    let mut a = rgb_to_arr(*color);
    if ui.color_edit_button_srgb(&mut a).changed() {
        *color = arr_to_rgb(a);
    }
}

impl ConfigApp {
    fn autosave(&mut self, ctx: &egui::Context) {
        if self.s == self.saved {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_millis(350) {
            ctx.request_repaint_after(Duration::from_millis(350));
            return;
        }
        match self.s.save() {
            Ok(()) => {
                if self.s.ui.theme != self.saved.ui.theme {
                    let dark = theme::is_dark(self.s.ui.theme);
                    self.pal = theme::palette(dark, win::accent_color(dark));
                    theme::apply(ctx, &self.pal);
                    win::style_window(TITLE_CONFIG, self.pal.dark, self.pal.bg_rgb);
                    self.logo = None;
                }
                self.saved = self.s.clone();
                self.error = None;
                win::notify_main(win::MSG_RELOAD);
            }
            Err(e) => self.error = Some(format!("Couldn't save settings: {e}")),
        }
        self.dirty_since = None;
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let logo = self
                .logo
                .get_or_insert_with(|| {
                    texture(ui.ctx(), "logo", &render::speaker_icon(64, Rgb::SKY_BLUE, 3, false), false)
                })
                .clone();
            ui.add(egui::Image::new(&logo).fit_to_exact_size(vec2(18.0, 18.0)));
            ui.label(RichText::new("volscroll").small().color(p.text));
        });
        ui.add_space(18.0);
        for page in Page::ALL {
            if theme::nav_item(ui, &p, page.icon(), page.title(), self.page == page).clicked() {
                self.page = page;
            }
            ui.add_space(2.0);
        }
    }

    fn font_card(&mut self, ui: &mut egui::Ui, target: FontTarget) {
        let p = self.pal;
        let spec = match target {
            FontTarget::Bar => self.s.status_bar.font.clone(),
            FontTarget::Tray => self.s.tray.font.clone(),
        };
        let clicked = theme::card(ui, &p, Some(icon::FONT), "Font", Some(&spec.describe()), |ui| {
            theme::button(ui, "Choose font").clicked()
        });
        if clicked {
            self.font_dialog = Some(FontDialog { target, spec, filter: String::new(), error: None });
        }
    }

    fn behavior(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let b = &mut self.s.behavior;
        theme::section(ui, &p, "Scrolling");
        theme::card(
            ui,
            &p,
            Some(icon::VOLUME),
            "Volume step",
            Some("How much each wheel notch over the taskbar changes the volume"),
            |ui| drag_u32(ui, &mut b.normal_step, 1..=100, " %"),
        );
        theme::card(
            ui,
            &p,
            None,
            "Precise step",
            Some("Used while holding Alt, and below the precise threshold"),
            |ui| drag_u32(ui, &mut b.precise_step, 1..=100, " %"),
        );
        theme::card(
            ui,
            &p,
            None,
            "Precise threshold",
            Some("Below this volume, scrolling always uses the precise step"),
            |ui| drag_u32(ui, &mut b.precise_threshold, 0..=100, " %"),
        );
        theme::card(ui, &p, None, "Invert scrolling direction", None, |ui| theme::toggle(ui, &p, &mut b.invert_scroll));
        theme::card(
            ui,
            &p,
            None,
            "Scroll while the taskbar is hidden",
            Some("Also react over the taskbar's area when it's auto-hidden or covered by a full-screen window"),
            |ui| theme::toggle(ui, &p, &mut b.ignore_taskbar_visibility),
        );
        theme::card(
            ui,
            &p,
            None,
            "Keep the wheel from reaching the taskbar",
            Some("Prevents double steps over the Windows 11 volume icon"),
            |ui| theme::toggle(ui, &p, &mut b.consume_wheel),
        );

        theme::section(ui, &p, "Hotkeys");
        theme::card(
            ui,
            &p,
            Some(icon::KEYBOARD),
            "Ctrl + scroll mutes and unmutes",
            Some("Scroll down to mute, up to unmute"),
            |ui| theme::toggle(ui, &p, &mut b.ctrl_mute),
        );
        theme::card(ui, &p, None, "Alt + scroll uses precise steps", None, |ui| {
            theme::toggle(ui, &p, &mut b.alt_precise)
        });
        theme::card(ui, &p, None, "Shift + scroll switches playback devices", None, |ui| {
            theme::toggle(ui, &p, &mut b.shift_device)
        });
        let shift = b.shift_device;
        theme::card(ui, &p, None, "Wrap around after the last device", None, |ui| {
            ui.add_enabled_ui(shift, |ui| theme::toggle(ui, &p, &mut b.device_switch_wrap))
        });

        theme::section(ui, &p, "Status bar");
        theme::card(ui, &p, Some(icon::MONITOR), "Show the status bar while scrolling", None, |ui| {
            theme::toggle(ui, &p, &mut b.show_status_bar)
        });
        theme::card(ui, &p, None, "Hide it after", Some("Milliseconds without scrolling"), |ui| {
            ui.add(egui::DragValue::new(&mut b.auto_hide_ms).range(100..=10_000).speed(10).suffix(" ms"))
        });

        theme::section(ui, &p, "Startup and reliability");
        let mut auto = self.autostart;
        theme::card(ui, &p, Some(icon::POWER), "Start with Windows", Some("Run volscroll when you sign in"), |ui| {
            if theme::toggle(ui, &p, &mut auto).changed() {
                match autostart::set_enabled(auto) {
                    Ok(()) => self.autostart = auto,
                    Err(e) => self.error = Some(format!("Couldn't change the startup setting: {e}")),
                }
            }
        });
        theme::card(
            ui,
            &p,
            None,
            "Keep volscroll running",
            Some("Restart it automatically if it crashes or stops responding"),
            |ui| theme::toggle(ui, &p, &mut b.keep_alive),
        );
        theme::card(
            ui,
            &p,
            None,
            "Run as administrator",
            Some(
                "Only needed to scroll while an elevated window has focus. Windows asks for permission at every start.",
            ),
            |ui| theme::toggle(ui, &p, &mut b.request_admin),
        );
    }

    fn preview_controls(&mut self, ui: &mut egui::Ui, message: bool) {
        let p = self.pal;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Preview").color(p.text2));
            ui.add_space(8.0);
            theme::slider(ui, &p, &mut self.preview_pct, 0.0..=100.0, 180.0);
            ui.label(format!("{:.0}%", self.preview_pct));
            ui.add_space(16.0);
            ui.checkbox(&mut self.preview_muted, "Muted");
            if message {
                ui.checkbox(&mut self.preview_message, "Device message");
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        // Preview first, like the Personalization pages.
        let ppp = ui.ctx().pixels_per_point();
        let content = if self.preview_message {
            BarContent::Device { index: 2, count: 3, name: "Speakers (Realtek Audio)".into() }
        } else {
            BarContent::Volume { pct: self.preview_pct.round() as u32, muted: self.preview_muted }
        };
        let font = self.fonts.resolve(&self.s.status_bar.font);
        let pm = render::render_bar(&self.s.status_bar, &font, ppp, &content);
        let tex = texture(ui.ctx(), "bar_preview", &pm, true);
        let size = vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp);
        let tint = Color32::from_white_alpha((self.s.status_bar.opacity * 255.0) as u8);
        theme::plain_card(ui, &p, |ui| {
            ui.columns(2, |cols| {
                for (col, bg) in cols.iter_mut().zip([Color32::from_rgb(28, 28, 28), Color32::from_rgb(238, 238, 238)])
                {
                    egui::Frame::new().fill(bg).corner_radius(4).inner_margin(Margin::same(20)).show(col, |ui| {
                        ui.set_min_width(ui.available_width());
                        let h = size.y.max(56.0);
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), h),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| ui.add(egui::Image::new(&tex).fit_to_exact_size(size).tint(tint)),
                        );
                    });
                }
            });
            ui.add_space(8.0);
            self.preview_controls(ui, true);
        });

        let sb = &mut self.s.status_bar;
        theme::section(ui, &p, "Appearance");
        theme::card(ui, &p, Some(icon::MONITOR), "Style", None, |ui| {
            egui::ComboBox::from_id_salt("bar_style").selected_text(sb.style.label()).show_ui(ui, |ui| {
                for st in BarStyle::ALL {
                    ui.selectable_value(&mut sb.style, st, st.label());
                }
            })
        });
        let classic = sb.style == BarStyle::Classic;
        theme::card(ui, &p, None, "Corner radius", None, |ui| {
            ui.add_enabled(!classic, egui::DragValue::new(&mut sb.corner_radius).range(0..=40).suffix(" px"))
        });
        theme::card(ui, &p, None, "Padding", Some("Extra space around the text (width, height)"), |ui| {
            drag_u32(ui, &mut sb.padding_h, 0..=100, " px");
            drag_u32(ui, &mut sb.padding_w, 0..=100, " px");
        });
        self.font_card(ui, FontTarget::Bar);

        let p = self.pal;
        let sb = &mut self.s.status_bar;
        theme::section(ui, &p, "Colors");
        let dark_styles = matches!(sb.style, BarStyle::Flyout | BarStyle::Minimal);
        theme::card(ui, &p, Some(icon::COLOR), "Bar color", Some("Fixed colour, or red → green by volume"), |ui| {
            let r = theme::toggle_labeled(ui, &p, &mut sb.color_gradient, Some("Gradient"));
            ui.add_enabled_ui(!sb.color_gradient, |ui| color_button(ui, &mut sb.color));
            r
        });
        theme::card(
            ui,
            &p,
            None,
            "Text color",
            Some(if dark_styles {
                "Flyout and Minimal use light text unless the gradient is on"
            } else {
                "Fixed colour, or red → green by volume"
            }),
            |ui| {
                let r = theme::toggle_labeled(ui, &p, &mut sb.text_gradient, Some("Gradient"));
                ui.add_enabled_ui(!sb.text_gradient, |ui| color_button(ui, &mut sb.text_color));
                r
            },
        );
        theme::card(ui, &p, None, "Opacity", None, |ui| {
            ui.label(format!("{:.0}%", sb.opacity * 100.0));
            let mut v = sb.opacity * 100.0;
            if theme::slider(ui, &p, &mut v, 10.0..=100.0, 200.0).changed() {
                sb.opacity = (v.round() / 100.0).clamp(0.1, 1.0);
            }
        });
    }

    fn tray(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let font = self.fonts.resolve(&self.s.tray.font);
        let state = TrayState::Volume { pct: self.preview_pct.round() as u32, muted: self.preview_muted };
        let ppp = ui.ctx().pixels_per_point();
        theme::plain_card(ui, &p, |ui| {
            ui.columns(2, |cols| {
                for (i, (col, bg)) in
                    cols.iter_mut().zip([Color32::from_rgb(28, 28, 28), Color32::from_rgb(238, 238, 238)]).enumerate()
                {
                    egui::Frame::new().fill(bg).corner_radius(4).inner_margin(Margin::symmetric(20, 16)).show(
                        col,
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 18.0;
                                for size in [16u32, 20, 24, 32] {
                                    let px = (size as f32 * ppp).round() as u32;
                                    let pm = render::render_tray(&TrayInput {
                                        tray: &self.s.tray,
                                        font: &font,
                                        auto_size: px,
                                        state,
                                    });
                                    let tex = texture(ui.ctx(), &format!("tray{i}_{size}"), &pm, true);
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp)),
                                    )
                                    .on_hover_text(format!("{size} px (100% scale) … {} px at 200%", size * 2));
                                }
                            });
                        },
                    );
                }
            });
            ui.add_space(8.0);
            self.preview_controls(ui, false);
        });

        let t = &mut self.s.tray;
        theme::section(ui, &p, "Appearance");
        theme::card(ui, &p, Some(icon::PERSONALIZE), "Style", None, |ui| {
            egui::ComboBox::from_id_salt("tray_style").selected_text(t.style.label()).show_ui(ui, |ui| {
                for st in TrayStyle::ALL {
                    ui.selectable_value(&mut t.style, st, st.label());
                }
            })
        });
        theme::card(ui, &p, Some(icon::MUTE), "When muted", None, |ui| {
            egui::ComboBox::from_id_salt("mute_style").selected_text(t.mute_style.label()).show_ui(ui, |ui| {
                for st in MuteStyle::ALL {
                    ui.selectable_value(&mut t.mute_style, st, st.label());
                }
            })
        });
        theme::card(ui, &p, Some(icon::COLOR), "Color", Some("Fixed colour, or red → green by volume"), |ui| {
            let r = theme::toggle_labeled(ui, &p, &mut t.color_gradient, Some("Gradient"));
            ui.add_enabled_ui(!t.color_gradient, |ui| color_button(ui, &mut t.color));
            r
        });
        if t.style == TrayStyle::Badge && !t.color_gradient {
            theme::card(
                ui,
                &p,
                None,
                "Badge color",
                Some("The text colour is picked automatically for contrast"),
                |ui| color_button(ui, &mut t.badge_color),
            );
        }
        self.font_card(ui, FontTarget::Tray);

        let p = self.pal;
        let t = &mut self.s.tray;
        theme::section(ui, &p, "Advanced");
        theme::card(
            ui,
            &p,
            None,
            "Custom size and position",
            Some("Override the automatic icon size; the font size then sets the starting size"),
            |ui| theme::toggle(ui, &p, &mut t.override_auto),
        );
        if t.override_auto {
            theme::card(ui, &p, None, "Icon size", Some("Width × height in pixels"), |ui| {
                drag_u32(ui, &mut t.height, 1..=256, " px");
                ui.label("×");
                drag_u32(ui, &mut t.width, 1..=256, " px");
            });
            theme::card(ui, &p, None, "Offset", Some("Move the drawing horizontally and vertically"), |ui| {
                ui.add(egui::DragValue::new(&mut t.offset_y).range(-64..=64).prefix("y ").suffix(" px"));
                ui.add(egui::DragValue::new(&mut t.offset_x).range(-64..=64).prefix("x ").suffix(" px"));
            });
            theme::card(ui, &p, None, "Smooth edges", Some("Anti-aliasing; turn off for crisp pixel edges"), |ui| {
                theme::toggle(ui, &p, &mut t.antialias)
            });
        }
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let logo = self.logo.clone();
        theme::plain_card(ui, &p, |ui| {
            egui::Sides::new().show(
                ui,
                |ui| {
                    if let Some(l) = &logo {
                        ui.add(egui::Image::new(l).fit_to_exact_size(vec2(40.0, 40.0)));
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("volscroll").text_style(theme::subtitle_style()).color(p.text));
                        ui.label(RichText::new(format!("Version {}", crate::update::CURRENT)).color(p.text2));
                    });
                },
                |ui| {
                    if theme::accent_button(ui, &p, "Check for updates").clicked() {
                        open_window("update");
                    }
                },
            );
        });

        theme::section(ui, &p, "Appearance");
        let th = &mut self.s.ui.theme;
        theme::card(ui, &p, Some(icon::PERSONALIZE), "App theme", Some("Colours of the volscroll windows"), |ui| {
            egui::ComboBox::from_id_salt("theme").selected_text(th.label()).show_ui(ui, |ui| {
                for t in Theme::ALL {
                    ui.selectable_value(th, t, t.label());
                }
            })
        });

        theme::section(ui, &p, "Files");
        let cfg = crate::settings::config_path();
        theme::card(ui, &p, Some(icon::FOLDER), "Settings file", Some(&cfg.display().to_string()), |ui| {
            if theme::button(ui, "Open folder").clicked() {
                if let Some(d) = cfg.parent() {
                    let _ = std::fs::create_dir_all(d);
                    win::open(&d.to_string_lossy());
                }
            }
        });
        let fd = crate::settings::fonts_dir();
        theme::card(
            ui,
            &p,
            Some(icon::FONT),
            "Custom fonts folder",
            Some("Drop .ttf / .otf files here to use them"),
            |ui| {
                if theme::button(ui, "Open folder").clicked() {
                    let _ = std::fs::create_dir_all(&fd);
                    win::open(&fd.to_string_lossy());
                }
            },
        );

        theme::section(ui, &p, "Reset");
        let mut reset = false;
        theme::card(
            ui,
            &p,
            Some(icon::RESET),
            "Restore default settings",
            Some("Behavior, status bar, tray icon and theme"),
            |ui| {
                reset = theme::button(ui, "Reset").clicked();
            },
        );
        if reset {
            self.s = Settings { first_run_done: self.s.first_run_done, ..Settings::default() };
        }

        theme::section(ui, &p, "Related links");
        ui.horizontal(|ui| {
            ui.hyperlink_to("Project on GitHub", "https://github.com/alfablac/volscroll-rust");
            ui.add_space(16.0);
            ui.hyperlink_to("Original tb-vol-scroll", "https://github.com/dvingerh/tb-vol-scroll");
        });
    }

    fn font_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.font_dialog.take() else { return };
        let p = self.pal;
        let mut done: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::new("font_dialog"))
            .frame(
                egui::Frame::new()
                    .fill(p.popup)
                    .corner_radius(8)
                    .stroke(egui::Stroke::new(1.0_f32, p.control_border))
                    .inner_margin(Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(RichText::new("Choose a font").text_style(theme::subtitle_style()).color(p.text));
                ui.add_space(12.0);
                ui.add(
                    egui::TextEdit::singleline(&mut d.filter)
                        .hint_text("Search fonts")
                        .desired_width(f32::INFINITY)
                        .margin(vec2(10.0, 7.0)),
                );
                ui.add_space(6.0);
                let f = d.filter.to_lowercase();
                let list: Vec<&String> =
                    self.families.iter().filter(|n| f.is_empty() || n.to_lowercase().contains(&f)).collect();
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(4)
                    .stroke(egui::Stroke::new(1.0_f32, p.card_border))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(190.0).auto_shrink([false, false]).show_rows(
                            ui,
                            30.0,
                            list.len(),
                            |ui, range| {
                                for name in &list[range] {
                                    let selected = d.spec.file.is_none() && d.spec.family == **name;
                                    let r = ui.add_sized(
                                        vec2(ui.available_width(), 28.0),
                                        egui::SelectableLabel::new(selected, name.as_str()),
                                    );
                                    if r.clicked() {
                                        d.spec.family = (*name).clone();
                                        d.spec.file = None;
                                    }
                                }
                            },
                        );
                    });
                ui.add_space(10.0);
                egui::Grid::new("font_opts").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    ui.label("Weight");
                    egui::ComboBox::from_id_salt("weight")
                        .selected_text(format!("{} ({})", weight_name(d.spec.weight), d.spec.weight))
                        .show_ui(ui, |ui| {
                            for w in (100..=900).step_by(100) {
                                ui.selectable_value(&mut d.spec.weight, w, format!("{} ({w})", weight_name(w)));
                            }
                        });
                    ui.end_row();
                    ui.label("Size");
                    ui.add(egui::DragValue::new(&mut d.spec.size).range(4.0..=200.0).speed(0.25).suffix(" pt"));
                    ui.end_row();
                    ui.label("Italic");
                    theme::toggle(ui, &p, &mut d.spec.italic);
                    ui.end_row();
                    ui.label("Font file");
                    ui.horizontal(|ui| {
                        if theme::button(ui, "Browse…").clicked() {
                            if let Some(path) = win::pick_font_file() {
                                match fonts::import_font_file(&path) {
                                    Ok(dst) => {
                                        let fams = FontCache::families_in_file(&dst);
                                        d.spec.family = fams.first().cloned().unwrap_or_else(|| d.spec.family.clone());
                                        d.spec.file = Some(dst.to_string_lossy().into_owned());
                                        d.error = None;
                                    }
                                    Err(e) => d.error = Some(format!("Couldn't import the font: {e}")),
                                }
                            }
                        }
                        if d.spec.file.is_some() && ui.link("Use an installed font").clicked() {
                            d.spec.file = None;
                        }
                    });
                    ui.end_row();
                });
                if let Some(f) = &d.spec.file {
                    ui.label(RichText::new(f).small().color(p.text2));
                }
                if let Some(e) = &d.error {
                    ui.colored_label(Color32::from_rgb(255, 99, 97), e);
                }
                ui.add_space(10.0);
                let font = self.fonts.resolve(&d.spec);
                let ppp = ctx.pixels_per_point();
                let px = (d.spec.size * 96.0 / 72.0 * ppp).clamp(10.0 * ppp, 40.0 * ppp);
                let pm = render::text_sample(&font, px, "The quick brown fox 0123456789 %", color32_to_rgb(p.text));
                let tex = texture(ctx, "font_preview", &pm, true);
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(4)
                    .stroke(egui::Stroke::new(1.0_f32, p.card_border))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.add(
                                egui::Image::new(&tex)
                                    .fit_to_exact_size(vec2(pm.width() as f32 / ppp, pm.height() as f32 / ppp)),
                            );
                        });
                    });
                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, "Cancel").clicked() {
                        done = Some(false);
                    }
                    if theme::accent_button(ui, &p, "Select").clicked() {
                        done = Some(true);
                    }
                });
            });
        if modal.should_close() && done.is_none() {
            done = Some(false);
        }
        match done {
            Some(true) => {
                match d.target {
                    FontTarget::Bar => self.s.status_bar.font = d.spec,
                    FontTarget::Tray => self.s.tray.font = d.spec,
                }
                self.fonts = FontCache::new();
                self.families = self.fonts.families();
            }
            Some(false) => {}
            None => self.font_dialog = Some(d),
        }
    }
}

impl eframe::App for ConfigApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_no += 1;
        style_frame(self.frame_no, TITLE_CONFIG, &self.pal);
        let p = self.pal;
        egui::SidePanel::left("nav")
            .exact_width(280.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 8 }))
            .show(ctx, |ui| self.nav(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin { left: 20, right: 0, top: 10, bottom: 0 }))
            .show(ctx, |ui| {
                ui.label(RichText::new(self.page.title()).text_style(theme::title_style()).color(p.text));
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::from_rgb(255, 99, 97), e);
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(Margin { left: 0, right: 28, top: 0, bottom: 24 }).show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(1000.0));
                        match self.page {
                            Page::Behavior => self.behavior(ui),
                            Page::StatusBar => self.status_bar(ui),
                            Page::Tray => self.tray(ui),
                            Page::About => self.about(ui),
                        }
                    });
                });
            });
        self.font_dialog(ctx);
        self.autosave(ctx);
    }
}
