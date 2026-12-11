//! Taskbar detection (primary and secondary taskbars) and screen geometry.

use crate::win::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetAncestor, GetClassNameW, GetWindowRect, WindowFromPoint, GA_ROOT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Bottom = 0,
    Top = 1,
    Left = 2,
    Right = 3,
}

impl Edge {
    pub fn from_isize(v: isize) -> Edge {
        match v {
            1 => Edge::Top,
            2 => Edge::Left,
            3 => Edge::Right,
            _ => Edge::Bottom,
        }
    }
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn is_taskbar_class(c: &str) -> bool {
    c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd"
}

fn rect_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

pub fn monitor_info(m: HMONITOR) -> MONITORINFO {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut mi);
    }
    mi
}

/// All taskbar windows: the primary one plus one per secondary monitor.
pub fn all_taskbars() -> Vec<HWND> {
    let mut v = Vec::new();
    let primary = wide("Shell_TrayWnd");
    let secondary = wide("Shell_SecondaryTrayWnd");
    unsafe {
        if let Ok(h) = FindWindowW(PCWSTR(primary.as_ptr()), PCWSTR::null()) {
            if !h.is_invalid() {
                v.push(h);
            }
        }
        let mut prev = HWND::default();
        while let Ok(h) = FindWindowExW(None, prev, PCWSTR(secondary.as_ptr()), PCWSTR::null()) {
            if h.is_invalid() {
                break;
            }
            v.push(h);
            prev = h;
        }
    }
    v
}

/// Which screen edge the given taskbar window is docked to.
pub fn edge_of(h: HWND) -> Edge {
    let r = rect_of(h);
    let mi = monitor_info(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) });
    let m = mi.rcMonitor;
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w >= hgt {
        if (r.top + r.bottom) / 2 > (m.top + m.bottom) / 2 {
            Edge::Bottom
        } else {
            Edge::Top
        }
    } else if (r.left + r.right) / 2 > (m.left + m.right) / 2 {
        Edge::Right
    } else {
        Edge::Left
    }
}

/// If `pt` is over a taskbar, return its edge. With `ignore_visibility`, the taskbar's area
/// counts even when it is auto-hidden or covered by another window.
pub fn taskbar_under(pt: POINT, ignore_visibility: bool) -> Option<Edge> {
    unsafe {
        let h = WindowFromPoint(pt);
        if !h.is_invalid() {
            let root = GetAncestor(h, GA_ROOT);
            if !root.is_invalid() && is_taskbar_class(&class_name(root)) {
                return Some(edge_of(root));
            }
        }
    }
    if ignore_visibility {
        for tb in all_taskbars() {
            if contains(&rect_of(tb), pt) {
                return Some(edge_of(tb));
            }
        }
    }
    None
}

/// DPI of the monitor containing `pt`.
pub fn dpi_at(pt: POINT) -> u32 {
    unsafe {
        let m = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (96u32, 96u32);
        if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() {
            x
        } else {
            96
        }
    }
}

pub fn monitor_rect_at(pt: POINT) -> RECT {
    monitor_info(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) }).rcMonitor
}

/// A screen rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for WorkArea {
    fn from(r: RECT) -> Self {
        WorkArea { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

/// Primary taskbar: (edge, work area of its monitor, its DPI).
pub fn primary() -> (Edge, WorkArea, u32) {
    match all_taskbars().first() {
        Some(&h) => {
            let mi = monitor_info(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) });
            let dpi = unsafe { GetDpiForWindow(h) };
            (edge_of(h), mi.rcWork.into(), if dpi == 0 { 96 } else { dpi })
        }
        None => {
            let mi = monitor_info(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTONEAREST) });
            (Edge::Bottom, mi.rcWork.into(), 96)
        }
    }
}

/// DPI of the primary taskbar (for sizing the tray icon).
pub fn tray_dpi() -> u32 {
    primary().2
}
