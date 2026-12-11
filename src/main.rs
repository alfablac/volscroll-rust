#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Arguments (compatible with tb-vol-scroll):
//!   trayless        run without a tray icon
//!   administrator   (internal) already elevated, don't ask again
//!   updated         (internal) show the "update complete" notification
//!   --ui <kind>     open a window: config | devices | slider | update
//!   --worker        (internal) the tray process, started and watched by the supervisor

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--ui") {
        let kind = args.get(1).map(String::as_str).unwrap_or("");
        std::process::exit(volscroll::ui::run(kind));
    }
    #[cfg(windows)]
    {
        if args.first().map(String::as_str) == Some("--worker") {
            std::process::exit(volscroll::app::run(args[1..].to_vec()));
        }
        volscroll::supervisor::run(args);
    }
    #[cfg(not(windows))]
    eprintln!("volscroll's tray part only runs on Windows. Preview the windows with: cargo run -- --ui config");
}
