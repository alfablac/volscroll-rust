//! Update window: checks GitHub releases, downloads and installs the new executable.

use super::*;
use crate::update::{self, Release};
use crate::win;
use eframe::egui::{self, Color32, RichText};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
enum State {
    Checking,
    UpToDate(String),
    Available(Release),
    Downloading,
    Installing,
    Failed(String),
}

struct UpdateApp {
    state: Arc<Mutex<State>>,
}

pub fn run() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_UPDATE)
            .with_inner_size([400.0, 190.0])
            .with_resizable(false)
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_UPDATE,
        opts,
        Box::new(|cc| {
            install_ui_font(&cc.egui_ctx, &crate::fonts::FontCache::new());
            let app = UpdateApp { state: Arc::new(Mutex::new(State::Checking)) };
            app.check(cc.egui_ctx.clone());
            Ok(Box::new(app))
        }),
    )
}

impl UpdateApp {
    fn set(&self, s: State, ctx: &egui::Context) {
        *self.state.lock().unwrap() = s;
        ctx.request_repaint();
    }

    fn check(&self, ctx: egui::Context) {
        let st = self.state.clone();
        std::thread::spawn(move || {
            let s = match update::latest() {
                Ok(r) if update::is_newer(&r.tag, update::CURRENT) => State::Available(r),
                Ok(r) => State::UpToDate(r.tag),
                Err(e) => State::Failed(e),
            };
            *st.lock().unwrap() = s;
            ctx.request_repaint();
        });
    }

    fn install(&self, rel: Release, ctx: egui::Context) {
        let Some(url) = rel.asset_url.clone() else {
            self.set(State::Failed("This release has no .exe attached.".into()), &ctx);
            return;
        };
        self.set(State::Downloading, &ctx);
        let st = self.state.clone();
        std::thread::spawn(move || {
            let r = update::download(&url).and_then(|p| update::install_and_restart(&p));
            match r {
                Ok(()) => {
                    *st.lock().unwrap() = State::Installing;
                    win::notify_main(win::MSG_QUIT);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => *st.lock().unwrap() = State::Failed(e),
            }
            ctx.request_repaint();
        });
    }
}

impl eframe::App for UpdateApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let state = self.state.lock().unwrap().clone();
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::Grid::new("versions").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                ui.label("Current version:");
                ui.label(RichText::new(update::CURRENT).strong());
                ui.end_row();
                ui.label("Latest version:");
                match &state {
                    State::Checking => ui.label("Loading…"),
                    State::UpToDate(t) => ui.label(RichText::new(t.trim_start_matches('v')).strong()),
                    State::Available(r) => ui.label(
                        RichText::new(format!(
                            "{}{}",
                            r.tag.trim_start_matches('v'),
                            if r.prerelease { " (pre-release)" } else { "" }
                        ))
                        .strong()
                        .color(Color32::from_rgb(60, 180, 75)),
                    ),
                    _ => ui.label("—"),
                };
                ui.end_row();
            });
            ui.add_space(8.0);
            match &state {
                State::Checking => {
                    ui.spinner();
                }
                State::UpToDate(_) => {
                    ui.label("You are running the latest version.");
                }
                State::Available(_) => {
                    ui.label("A new version is available.");
                }
                State::Downloading => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Downloading…");
                    });
                }
                State::Installing => {
                    ui.label("Installing and restarting…");
                }
                State::Failed(e) => {
                    ui.colored_label(Color32::from_rgb(220, 60, 60), format!("Update check failed: {e}"));
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if let State::Available(r) = &state {
                    if ui.button(RichText::new("Download & Install").strong()).clicked() {
                        self.install(r.clone(), ctx.clone());
                    }
                }
                if ui.button("View releases").clicked() {
                    win::open(&update::releases_url());
                }
                if ui.button("Close").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}
