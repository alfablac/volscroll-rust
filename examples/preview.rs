//! Renders every tray-icon and status-bar style into `docs/styles.png`.
//! `cargo run --example preview` (works on any OS — rendering is platform independent).

use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};
use volscroll::fonts::FontCache;
use volscroll::render::*;
use volscroll::settings::*;

fn blit(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, scale: f32) {
    let paint = PixmapPaint { quality: FilterQuality::Nearest, ..Default::default() };
    dst.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &paint,
        Transform::from_scale(scale, scale).post_translate(x as f32, y as f32),
        None,
    );
}

fn main() {
    let mut fc = FontCache::new();
    let s = Settings::default();
    let font = fc.resolve(&s.tray.font);
    let states = [
        TrayState::Volume { pct: 8, muted: false },
        TrayState::Volume { pct: 42, muted: false },
        TrayState::Volume { pct: 77, muted: false },
        TrayState::Volume { pct: 100, muted: false },
        TrayState::Volume { pct: 60, muted: true },
    ];
    let cell = 44;
    let rows = TrayStyle::ALL.len() as u32;
    let (w, h) = (1300u32, rows * (cell as u32 + 12) + 4 * 70 + 60);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(Color::from_rgba8(230, 230, 230, 255));
    let dark = {
        let mut p = Pixmap::new(5 * cell as u32 + 8, cell as u32 + 8).unwrap();
        p.fill(Color::from_rgba8(32, 32, 32, 255));
        p
    };
    let light = {
        let mut p = Pixmap::new(5 * cell as u32 + 8, cell as u32 + 8).unwrap();
        p.fill(Color::from_rgba8(243, 243, 243, 255));
        p
    };
    let mutes = [MuteStyle::SpeakerCross, MuteStyle::Letter, MuteStyle::Dimmed];
    for (r, style) in TrayStyle::ALL.iter().enumerate() {
        let y = 10 + r as i32 * (cell + 12);
        let mut t = s.tray.clone();
        t.style = *style;
        t.mute_style = mutes[r % 3];
        // 32 px icons on a dark and a light taskbar, then the same icons at 16 px enlarged x2.
        blit(&mut sheet, &dark, 10, y - 4, 1.0);
        blit(&mut sheet, &light, 10 + 5 * cell + 20, y - 4, 1.0);
        for (i, st) in states.iter().enumerate() {
            let pm = render_tray(&TrayInput { tray: &t, font: &font, auto_size: 32, state: *st });
            blit(&mut sheet, &pm, 16 + i as i32 * cell, y + 2, 1.0);
            blit(&mut sheet, &pm, 16 + 5 * cell + 20 + i as i32 * cell, y + 2, 1.0);
            let small = render_tray(&TrayInput { tray: &t, font: &font, auto_size: 16, state: *st });
            blit(&mut sheet, &small, 40 + 10 * cell + i as i32 * cell, y + 4, 2.0);
        }
    }
    let mut y = 20 + rows as i32 * (cell + 12);
    for style in BarStyle::ALL {
        let mut b = s.status_bar.clone();
        b.style = style;
        let mut x = 10;
        for c in [
            BarContent::Volume { pct: 18, muted: false },
            BarContent::Volume { pct: 73, muted: false },
            BarContent::Volume { pct: 0, muted: true },
            BarContent::Device { index: 2, count: 3, name: "Headphones".into() },
        ] {
            let pm = render_bar(&b, &font, 1.5, &c);
            blit(&mut sheet, &pm, x, y, 1.0);
            x += pm.width() as i32 + 16;
        }
        y += 70;
    }
    std::fs::create_dir_all("docs").unwrap();
    sheet.save_png("docs/styles.png").unwrap();
    println!("wrote docs/styles.png");
}
