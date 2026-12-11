#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Arguments (compatible with tb-vol-scroll):
//!   trayless        run without a tray icon
//!   administrator   (internal) already elevated, don't ask again
//!   updated         (internal) show the "update complete" notification
//!   --ui <kind>     (internal) open a window: config | devices | slider | update

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--ui") {
        let kind = args.get(1).map(String::as_str).unwrap_or("");
        std::process::exit(volscroll::ui::run(kind));
    }
    volscroll::app::run(args);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("volscroll only runs on Windows. To preview the styles: cargo run --example preview");
}
