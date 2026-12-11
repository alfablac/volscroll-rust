//! Stand-ins for the Windows-only modules so the egui windows can be built and
//! screenshotted on other systems (`cargo run -- --ui config`). Not used on Windows.

pub mod win {
    use crate::settings::Rgb;
    pub const MSG_RELOAD: &str = "volscroll.reload";
    pub const MSG_QUIT: &str = "volscroll.quit";
    pub fn init_com() {}
    pub fn dpi_aware() {}
    pub fn notify_main(_: &str) {}
    pub fn open(_: &str) -> bool {
        true
    }
    pub fn shell_execute(_: Option<&str>, _: &str, _: Option<&str>) -> bool {
        true
    }
    pub fn pick_font_file() -> Option<std::path::PathBuf> {
        None
    }
    pub fn system_dark_mode() -> bool {
        std::env::var("VOLSCROLL_THEME").map(|v| v != "light").unwrap_or(true)
    }
    pub fn accent_color(dark: bool) -> Rgb {
        if dark {
            Rgb(0x60, 0xCD, 0xFF)
        } else {
            Rgb(0x00, 0x5F, 0xB8)
        }
    }
    pub fn style_window(_: &str, _: bool, _: Rgb) {}
}

pub mod autostart {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ON: AtomicBool = AtomicBool::new(true);
    pub fn is_enabled() -> bool {
        ON.load(Ordering::Relaxed)
    }
    pub fn set_enabled(v: bool) -> std::io::Result<()> {
        ON.store(v, Ordering::Relaxed);
        Ok(())
    }
}

pub mod taskbar {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Edge {
        Bottom,
        Top,
        Left,
        Right,
    }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct WorkArea {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    pub fn primary() -> (Edge, WorkArea, u32) {
        (Edge::Bottom, WorkArea { left: 0, top: 0, right: 1280, bottom: 752 }, 96)
    }
}

pub mod audio {
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq)]
    pub struct DeviceInfo {
        pub id: String,
        pub name: String,
        pub bluetooth: bool,
        pub is_default: bool,
        pub volume: u32,
        pub muted: bool,
    }

    static STATE: Mutex<(usize, f32, bool)> = Mutex::new((0, 0.42, false));
    const NAMES: [(&str, bool); 3] = [
        ("Speakers (Realtek(R) Audio)", false),
        ("Headphones (WH-1000XM4)", true),
        ("LG ULTRAGEAR (NVIDIA High Definition Audio)", false),
    ];

    pub struct Audio;
    pub struct Endpoint {
        pub id: String,
        pub name: String,
        pub bluetooth: bool,
    }

    impl Audio {
        pub fn new() -> std::io::Result<Audio> {
            Ok(Audio)
        }
        pub fn default_id(&self) -> Option<String> {
            Some(STATE.lock().unwrap().0.to_string())
        }
        pub fn default_endpoint(&self) -> Option<Endpoint> {
            let i = STATE.lock().unwrap().0;
            Some(Endpoint { id: i.to_string(), name: NAMES[i].0.into(), bluetooth: NAMES[i].1 })
        }
        pub fn devices(&self) -> Vec<DeviceInfo> {
            let (d, v, m) = *STATE.lock().unwrap();
            NAMES
                .iter()
                .enumerate()
                .map(|(i, (n, bt))| DeviceInfo {
                    id: i.to_string(),
                    name: n.to_string(),
                    bluetooth: *bt,
                    is_default: i == d,
                    volume: if i == d { (v * 100.0) as u32 } else { 70 },
                    muted: i == d && m,
                })
                .collect()
        }
        pub fn set_default(&self, id: &str) -> std::io::Result<()> {
            STATE.lock().unwrap().0 = id.parse().unwrap_or(0);
            Ok(())
        }
    }

    impl Endpoint {
        pub fn get_volume_scalar(&self) -> f32 {
            STATE.lock().unwrap().1
        }
        pub fn set_volume(&self, pct: u32) {
            STATE.lock().unwrap().1 = pct as f32 / 100.0;
        }
        pub fn is_muted(&self) -> bool {
            STATE.lock().unwrap().2
        }
        pub fn set_mute(&self, m: bool) {
            STATE.lock().unwrap().2 = m;
        }
        pub fn peak(&self) -> f32 {
            0.55
        }
    }
}

pub mod update {
    pub const REPO: &str = "alfablac/volscroll-rust";
    pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
    #[derive(Clone, Debug)]
    pub struct Release {
        pub tag: String,
        pub prerelease: bool,
        pub asset_url: Option<String>,
        pub html_url: String,
    }
    pub fn releases_url() -> String {
        format!("https://github.com/{REPO}/releases")
    }
    pub fn latest() -> Result<Release, String> {
        std::thread::sleep(std::time::Duration::from_millis(300));
        Ok(Release {
            tag: "v1.2.0".into(),
            prerelease: false,
            asset_url: Some(String::new()),
            html_url: releases_url(),
        })
    }
    pub fn is_newer(a: &str, b: &str) -> bool {
        a.trim_start_matches('v') != b
    }
    pub fn download(_: &str) -> Result<std::path::PathBuf, String> {
        Err("not available on this OS".into())
    }
    pub fn install_and_restart(_: &std::path::Path) -> Result<(), String> {
        Err("not available on this OS".into())
    }
}
