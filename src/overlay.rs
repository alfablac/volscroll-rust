//! The status bar: a click-through, per-pixel-alpha layered window shown near the cursor.

use crate::taskbar::Edge;
use crate::win::wide;
use tiny_skia::Pixmap;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WINDOW_EX_STYLE, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub struct Overlay {
    hwnd: HWND,
    pub size: (i32, i32),
    pub visible: bool,
}

/// Create a top-down 32-bit DIB section filled from `pm` as BGRA.
/// `premultiplied`: keep premultiplied alpha (layered windows) or demultiply (icons).
///
/// # Safety
/// `hdc` must be a valid device context.
pub unsafe fn pixmap_to_dib(hdc: HDC, pm: &Pixmap, premultiplied: bool) -> Option<HBITMAP> {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    if bits.is_null() {
        return None;
    }
    let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    for (i, p) in pm.pixels().iter().enumerate() {
        let c = if premultiplied {
            [p.blue(), p.green(), p.red(), p.alpha()]
        } else {
            let d = p.demultiply();
            [d.blue(), d.green(), d.red(), d.alpha()]
        };
        dst[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    Some(bmp)
}

unsafe extern "system" fn overlay_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

impl Overlay {
    pub fn new(hinst: HINSTANCE) -> Overlay {
        let class = wide("volscroll_overlay");
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(overlay_proc),
                hInstance: hinst,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(ex.0),
                PCWSTR(class.as_ptr()),
                PCWSTR(class.as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinst,
                None,
            )
            .unwrap_or_default();
            Overlay { hwnd, size: (1, 1), visible: false }
        }
    }

    /// Paint `pm` with global `opacity` and show at (x, y) without activating.
    pub fn show(&mut self, pm: &Pixmap, x: i32, y: i32, opacity: f32) {
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(screen);
            if let Some(bmp) = pixmap_to_dib(mem, pm, true) {
                let old = SelectObject(mem, bmp);
                let size = SIZE { cx: pm.width() as i32, cy: pm.height() as i32 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: (opacity.clamp(0.05, 1.0) * 255.0).round() as u8,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    screen,
                    Some(&POINT { x, y }),
                    Some(&size),
                    mem,
                    Some(&POINT { x: 0, y: 0 }),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(mem, old);
                let _ = DeleteObject(bmp);
                self.size = (size.cx, size.cy);
            }
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        self.visible = true;
    }

    pub fn move_to(&self, x: i32, y: i32) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
}

/// Where to place a `w`×`h` bar for a cursor at `cursor` over a taskbar on `edge`
/// (same offsets as tb-vol-scroll), kept inside `monitor`.
pub fn place(edge: Edge, cursor: POINT, w: i32, h: i32, scale: f32, monitor: RECT) -> (i32, i32) {
    let o = |v: f32| (v * scale).round() as i32;
    let (x, y) = match edge {
        Edge::Bottom => (cursor.x - w / 2, cursor.y - h - o(5.0) - o(10.0)),
        Edge::Top => (cursor.x - w / 2, cursor.y + o(25.0)),
        Edge::Left => (cursor.x + o(25.0), cursor.y - h / 2),
        Edge::Right => (cursor.x - w - o(25.0), cursor.y - h / 2),
    };
    (
        x.clamp(monitor.left, (monitor.right - w).max(monitor.left)),
        y.clamp(monitor.top, (monitor.bottom - h).max(monitor.top)),
    )
}
