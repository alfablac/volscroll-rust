//! Updates window, styled like Windows Update: status card with the main action on the right.

use super::theme::{self, icon, Pal};
use super::*;
use crate::settings::Settings;
use crate::update::{self, Release};
use crate::win;
use eframe::egui::{self, Margin, RichText};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
enum State {
    Checking,
    UpToDate,
    Available(Release),
    Downloading,
    Installing,
    Failed(String),
}

struct UpdateApp {
    state: Arc<Mutex<State>>,
    pal: Pal,
    frame_no: u32,
}

pub fn run() -> eframe::Result<()> {
    win::dpi_aware();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE_UPDATE)
            .with_inner_size([560.0, 230.0])
            .with_resizable(false)
            .with_icon(window_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE_UPDATE,
        opts,
        Box::new(|cc| {
            let pal = theme::setup(&cc.egui_ctx, &crate::fonts::FontCache::new(), Settings::load().ui.theme);
            let app = UpdateApp { state: Arc::new(Mutex::new(State::Checking)), pal, frame_no: 0 };
            app.check(cc.egui_ctx.clone());
            Ok(Box::new(app))
        }),
    )
}

impl UpdateApp {
    fn check(&self, ctx: egui::Context) {
        *self.state.lock().unwrap() = State::Checking;
        let st = self.state.clone();
        std::thread::spawn(move || {
            let s = match update::latest() {
                Ok(r) if update::is_newer(&r.tag, update::CURRENT) => State::Available(r),
                Ok(_) => State::UpToDate,
                Err(e) => State::Failed(e),
            };
            *st.lock().unwrap() = s;
            ctx.request_repaint();
        });
    }

    fn install(&self, rel: Release, ctx: egui::Context) {
        let Some(url) = rel.asset_url.clone() else {
            *self.state.lock().unwrap() = State::Failed("This release has no volscroll.exe attached.".into());
            return;
        };
        *self.state.lock().unwrap() = State::Downloading;
        let st = self.state.clone();
        std::thread::spawn(move || {
            match update::download(&url).and_then(|p| update::install_and_restart(&p)) {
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
        self.frame_no += 1;
        style_frame(self.frame_no, TITLE_UPDATE, &self.pal);
        let p = self.pal;
        let state = self.state.lock().unwrap().clone();
        let (title, desc) = match &state {
            State::Checking => ("Checking for updates…".to_string(), format!("Installed version {}", update::CURRENT)),
            State::UpToDate => {
                ("You're up to date".into(), format!("volscroll {} is the latest version", update::CURRENT))
            }
            State::Available(r) => (
                format!("volscroll {} is available", r.tag.trim_start_matches('v')),
                format!("Installed version {}{}", update::CURRENT, if r.prerelease { " · pre-release" } else { "" }),
            ),
            State::Downloading => ("Downloading…".into(), "This only takes a moment".into()),
            State::Installing => ("Installing and restarting…".into(), String::new()),
            State::Failed(e) => ("Couldn't check for updates".into(), e.clone()),
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(24, 20)))
            .show(ctx, |ui| {
                ui.label(RichText::new("Updates").text_style(theme::subtitle_style()).color(p.text));
                ui.add_space(14.0);
                let mut action = None;
                theme::card(ui, &p, Some(icon::SYNC), &title, Some(&desc), |ui| match &state {
                    State::Checking | State::Downloading | State::Installing => {
                        ui.spinner();
                    }
                    State::Available(r) => {
                        if theme::accent_button(ui, &p, "Download and install").clicked() {
                            action = Some(Some(r.clone()));
                        }
                    }
                    _ => {
                        if theme::button(ui, "Check again").clicked() {
                            action = Some(None);
                        }
                    }
                });
                match action {
                    Some(Some(r)) => self.install(r, ctx.clone()),
                    Some(None) => self.check(ctx.clone()),
                    None => {}
                }
                ui.add_space(10.0);
                if ui.link("Release notes and downloads").clicked() {
                    win::open(&update::releases_url());
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
