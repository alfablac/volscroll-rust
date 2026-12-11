//! The tray process: hidden window, notification-area icon, low-level mouse hook,
//! scroll actions and the status bar.
#![allow(clippy::missing_const_for_thread_local)]

use crate::audio::{Audio, DeviceNotifier, Endpoint, VolumeNotifier};
use crate::fonts::FontCache;
use crate::overlay::{self, Overlay};
use crate::render::{self, BarContent, TrayInput, TrayState};
use crate::settings::Settings;
use crate::taskbar::{self, Edge};
use crate::ui;
use crate::win::{self, copy_wide, wide};
use crate::{autostart, update};
use ab_glyph::FontArc;
use std::cell::RefCell;
use std::collections::HashMap;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, GetDC, ReleaseDC};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolumeCallback;
use windows::Win32::Media::Audio::IMMNotificationClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    GetSystemMetricsForDpi, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_WHEEL: u32 = WM_APP + 2;
const WM_APP_MOVE: u32 = WM_APP + 3;
const WM_APP_VOLUME: u32 = WM_APP + 4;
const WM_APP_DEVICES: u32 = WM_APP + 5;

const TIMER_HIDE_BAR: usize = 1;
const TIMER_CHILDREN: usize = 2;

const ID_TITLE: usize = 100;
const ID_DEVICES: usize = 101;
const ID_MIXER: usize = 102;
const ID_SLIDER: usize = 103;
const ID_CONFIG: usize = 104;
const ID_AUTOSTART: usize = 105;
const ID_UPDATE: usize = 106;
const ID_OPEN_DIR: usize = 107;
const ID_STARTUP_DIR: usize = 108;
const ID_RESTART: usize = 109;
const ID_RESTART_ADMIN: usize = 110;
const ID_EXIT: usize = 111;

const MOD_ALT: usize = 1;
const MOD_CTRL: usize = 2;
const MOD_SHIFT: usize = 4;

// State read by the low-level hook (which must return quickly and runs re-entrantly).
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static INPUT_ENABLED: AtomicBool = AtomicBool::new(false);
static IGNORE_VISIBILITY: AtomicBool = AtomicBool::new(false);
static CONSUME_WHEEL: AtomicBool = AtomicBool::new(false);
static OVERLAY_VISIBLE: AtomicBool = AtomicBool::new(false);
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);
static MUTEX: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

struct App {
    hwnd: HWND,
    args: Vec<String>,
    trayless: bool,
    admin: bool,
    settings: Settings,
    fonts: FontCache,
    tray_font: FontArc,
    bar_font: FontArc,
    audio: Option<Audio>,
    endpoint: Option<Endpoint>,
    vol_cb: IAudioEndpointVolumeCallback,
    dev_cb: IMMNotificationClient,
    overlay: Overlay,
    bar_edge: Edge,
    icon: HICON,
    icon_key: Option<(TrayState, u32)>,
    tray_added: bool,
    children: HashMap<&'static str, Child>,
    slider_seen_alive: Option<Instant>,
    hook_thread: u32,
    tray_retry: u32,
    msg_taskbar_created: u32,
    msg_reload: u32,
    msg_quit: u32,
}

fn hwnd_from(v: isize) -> HWND {
    HWND(v as *mut std::ffi::c_void)
}

fn has_arg(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a.trim_start_matches('-').eq_ignore_ascii_case(name))
}

fn message_box(text: &str, flags: MESSAGEBOX_STYLE) {
    let t = wide(text);
    let c = wide("volscroll");
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), flags);
    }
}

fn acquire_mutex() -> bool {
    let name = wide("Local\\volscroll-rust-single-instance");
    unsafe {
        match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(h) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(h);
                    false
                } else {
                    MUTEX.store(h.0 as isize, Ordering::SeqCst);
                    true
                }
            }
            Err(_) => true,
        }
    }
}

fn release_mutex() {
    let h = MUTEX.swap(0, Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(h as *mut std::ffi::c_void));
        }
    }
}

/// Relaunch this exe (optionally elevated). Returns true if the new process started.
fn relaunch(args: &[String], elevated: bool) -> bool {
    let mut a: Vec<String> = args
        .iter()
        .filter(|x| !has_arg(std::slice::from_ref(x), "administrator") && !has_arg(std::slice::from_ref(x), "updated"))
        .cloned()
        .collect();
    if elevated {
        a.push("administrator".into());
    }
    let exe = win::exe_path();
    release_mutex();
    let ok = if elevated {
        win::shell_execute(Some("runas"), &exe.to_string_lossy(), Some(&a.join(" ")))
    } else {
        std::process::Command::new(&exe).args(&a).spawn().is_ok()
    };
    if !ok {
        acquire_mutex();
    }
    ok
}

pub fn run(args: Vec<String>) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if !acquire_mutex() {
        message_box("Another instance is already running.", MB_OK | MB_ICONWARNING);
        std::process::exit(1);
    }
    let settings = Settings::load();
    if settings.behavior.request_admin && !win::is_admin() && !has_arg(&args, "administrator") && relaunch(&args, true)
    {
        return;
    }
    win::init_com();
    autostart::repair();

    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default() };
    let class = wide(win::MAIN_CLASS);
    let hwnd = unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(class.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
        .expect("CreateWindowExW failed")
    };
    MAIN_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

    let mut fonts = FontCache::new();
    let tray_font = fonts.resolve(&settings.tray.font);
    let bar_font = fonts.resolve(&settings.status_bar.font);
    let vol_cb: IAudioEndpointVolumeCallback = VolumeNotifier { hwnd: hwnd.0 as isize, msg: WM_APP_VOLUME }.into();
    let dev_cb: IMMNotificationClient = DeviceNotifier { hwnd: hwnd.0 as isize, msg: WM_APP_DEVICES }.into();

    let app = App {
        hwnd,
        trayless: has_arg(&args, "trayless"),
        admin: win::is_admin(),
        args: args.clone(),
        settings,
        fonts,
        tray_font,
        bar_font,
        audio: None,
        endpoint: None,
        vol_cb,
        dev_cb,
        overlay: Overlay::new(hinst),
        bar_edge: Edge::Bottom,
        icon: HICON::default(),
        icon_key: None,
        tray_added: false,
        children: HashMap::new(),
        slider_seen_alive: None,
        hook_thread: 0,
        tray_retry: 0,
        msg_taskbar_created: win::registered_message("TaskbarCreated"),
        msg_reload: win::registered_message(win::MSG_RELOAD),
        msg_quit: win::registered_message(win::MSG_QUIT),
    };
    // When elevated, let Explorer's (lower-integrity) messages through: TaskbarCreated so the icon
    // comes back after Explorer restarts, and the reload/quit messages from the windows.
    unsafe {
        for m in [app.msg_taskbar_created, app.msg_reload, app.msg_quit] {
            let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
        }
    }
    APP.with(|a| *a.borrow_mut() = Some(app));

    with_app(|a| {
        a.apply_settings();
        a.set_tray(TrayState::Starting, "volscroll: starting…");
        a.init_audio();
        a.hook_thread = start_hook_thread();
        if has_arg(&a.args, "updated") {
            a.balloon("Update complete", &format!("volscroll was updated to version {}.", update::CURRENT));
        }
        unsafe {
            SetTimer(a.hwnd, TIMER_CHILDREN, 100, None);
        }
    });

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    release_mutex();
}

/// Run `f` with the app state. Returns None if the state is busy (re-entrant message).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut guard) => guard.as_mut().map(f),
        Err(_) => None,
    })
}

/// The low-level mouse hook lives on its own thread with its own message loop, so a busy
/// UI thread (COM calls, font loading) can never make Windows drop the hook for timing out.
fn start_hook_thread() -> u32 {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hinst, 0).unwrap_or_default();
        let _ = tx.send(GetCurrentThreadId());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        if !hook.is_invalid() {
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    rx.recv().unwrap_or(0)
}

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let hwnd = hwnd_from(MAIN_HWND.load(Ordering::Relaxed));
        match wp.0 as u32 {
            WM_MOUSEWHEEL if INPUT_ENABLED.load(Ordering::Relaxed) => {
                if let Some(edge) = taskbar::taskbar_under(info.pt, IGNORE_VISIBILITY.load(Ordering::Relaxed)) {
                    let delta = (info.mouseData >> 16) as u16 as i16;
                    let down = |vk: u16| (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0;
                    let mut mods = 0;
                    if down(VK_MENU.0) {
                        mods |= MOD_ALT;
                    }
                    if down(VK_CONTROL.0) {
                        mods |= MOD_CTRL;
                    }
                    if down(VK_SHIFT.0) {
                        mods |= MOD_SHIFT;
                    }
                    let wparam = (delta as u16 as usize) | (mods << 16);
                    let _ = PostMessageW(hwnd, WM_APP_WHEEL, WPARAM(wparam), LPARAM(edge as isize));
                    if CONSUME_WHEEL.load(Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                }
            }
            WM_MOUSEMOVE if OVERLAY_VISIBLE.load(Ordering::Relaxed) && !MOVE_PENDING.swap(true, Ordering::Relaxed) => {
                let _ = PostMessageW(hwnd, WM_APP_MOVE, WPARAM(0), LPARAM(0));
            }
            _ => {}
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_APP_TRAY => {
            let event = (lp.0 as u32) & 0xFFFF;
            match event {
                WM_LBUTTONUP => {
                    if with_app(|a| a.endpoint.is_some()) == Some(true) {
                        with_app(|a| a.toggle_slider());
                    } else {
                        show_menu(hwnd);
                    }
                }
                WM_MBUTTONUP => {
                    with_app(|a| {
                        if let Some(ep) = &a.endpoint {
                            ep.set_mute(!ep.is_muted());
                        }
                    });
                }
                WM_CONTEXTMENU | WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            true
        }
        WM_APP_WHEEL => {
            let delta = (wp.0 & 0xFFFF) as u16 as i16;
            let mods = wp.0 >> 16;
            let edge = Edge::from_isize(lp.0);
            if with_app(|a| a.on_wheel(delta > 0, mods, edge)).is_none() {
                let _ = PostMessageW(hwnd, msg, wp, lp);
            }
            true
        }
        WM_APP_MOVE => {
            MOVE_PENDING.store(false, Ordering::Relaxed);
            with_app(|a| a.on_mouse_move());
            true
        }
        WM_APP_VOLUME => {
            with_app(|a| a.refresh_tray());
            true
        }
        WM_APP_DEVICES => {
            if with_app(|a| a.init_audio()).is_none() {
                let _ = PostMessageW(hwnd, msg, wp, lp);
            }
            true
        }
        WM_TIMER => {
            match wp.0 {
                TIMER_HIDE_BAR => {
                    let _ = KillTimer(hwnd, TIMER_HIDE_BAR);
                    with_app(|a| a.hide_bar());
                }
                TIMER_CHILDREN => {
                    with_app(|a| a.poll_children());
                }
                _ => {}
            }
            true
        }
        WM_COMMAND => {
            on_command(hwnd, wp.0 & 0xFFFF);
            true
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with_app(|a| {
                a.icon_key = None;
                a.refresh_tray();
            });
            false
        }
        WM_DESTROY => {
            with_app(|a| a.shutdown());
            PostQuitMessage(0);
            true
        }
        _ => {
            let ids = with_app(|a| (a.msg_taskbar_created, a.msg_reload, a.msg_quit));
            match ids {
                Some((tc, _, _)) if msg == tc => {
                    with_app(|a| {
                        a.tray_added = false;
                        a.icon_key = None;
                        a.refresh_tray();
                    });
                    true
                }
                Some((_, rl, _)) if msg == rl => {
                    with_app(|a| {
                        a.settings = Settings::load();
                        a.apply_settings();
                    });
                    true
                }
                Some((_, _, q)) if msg == q => {
                    let _ = DestroyWindow(hwnd);
                    true
                }
                _ => false,
            }
        }
    };
    if handled {
        LRESULT(0)
    } else {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn append(menu: HMENU, id: usize, text: &str, enabled: bool, checked: bool) {
    let t = wide(text);
    let mut flags = MF_STRING;
    if !enabled {
        flags |= MF_GRAYED;
    }
    if checked {
        flags |= MF_CHECKED;
    }
    unsafe {
        let _ = AppendMenuW(menu, flags, id, PCWSTR(t.as_ptr()));
    }
}

fn separator(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
}

/// The tray context menu. Built while the app state is borrowed, tracked after releasing it
/// (TrackPopupMenu runs a nested message loop).
fn show_menu(hwnd: HWND) {
    let Some((audio_ok, admin, autostart)) = with_app(|a| (a.endpoint.is_some(), a.admin, autostart::is_enabled()))
    else {
        return;
    };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let title = format!("volscroll {}{}", update::CURRENT, if admin { " (Administrator)" } else { "" });
        append(menu, ID_TITLE, &title, true, false);
        let _ = SetMenuDefaultItem(menu, ID_TITLE as u32, 0);
        separator(menu);
        append(menu, ID_DEVICES, "Audio Playback Devices", audio_ok, false);
        append(menu, ID_MIXER, "System Volume Mixer", true, false);
        append(menu, ID_SLIDER, "Volume Slider Control", audio_ok, false);
        separator(menu);
        append(menu, ID_CONFIG, "Configuration", true, false);
        append(menu, ID_AUTOSTART, "Start with Windows", true, autostart);
        append(menu, ID_UPDATE, "Check for Updates", true, false);
        separator(menu);
        append(menu, ID_OPEN_DIR, "Open Current Directory", true, false);
        append(menu, ID_STARTUP_DIR, "Open Startup Directory", true, false);
        separator(menu);
        append(menu, ID_RESTART, "Restart", true, false);
        if !admin {
            append(menu, ID_RESTART_ADMIN, "Restart (Administrator)", true, false);
        }
        append(menu, ID_EXIT, "Exit", true, false);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn on_command(hwnd: HWND, id: usize) {
    match id {
        ID_TITLE => {
            win::open(&format!("https://github.com/{}", update::REPO));
        }
        ID_DEVICES => {
            with_app(|a| a.spawn_ui("devices", ui::TITLE_DEVICES));
        }
        ID_MIXER => {
            win::shell_execute(Some("open"), "sndvol.exe", None);
        }
        ID_SLIDER => {
            with_app(|a| a.toggle_slider());
        }
        ID_CONFIG => {
            with_app(|a| a.spawn_ui("config", ui::TITLE_CONFIG));
        }
        ID_AUTOSTART => {
            let on = autostart::is_enabled();
            if let Err(e) = autostart::set_enabled(!on) {
                message_box(&format!("Could not change the startup setting:\n{e}"), MB_OK | MB_ICONERROR);
            }
        }
        ID_UPDATE => {
            with_app(|a| a.spawn_ui("update", ui::TITLE_UPDATE));
        }
        ID_OPEN_DIR => {
            if let Some(d) = crate::settings::exe_dir() {
                win::open(&d.to_string_lossy());
            }
        }
        ID_STARTUP_DIR => {
            win::shell_execute(Some("open"), "explorer.exe", Some("shell:startup"));
        }
        ID_RESTART | ID_RESTART_ADMIN => {
            let args = with_app(|a| a.args.clone()).unwrap_or_default();
            if relaunch(&args, id == ID_RESTART_ADMIN) {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
        ID_EXIT => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        _ => {}
    }
}

impl App {
    fn apply_settings(&mut self) {
        let b = &self.settings.behavior;
        IGNORE_VISIBILITY.store(b.ignore_taskbar_visibility, Ordering::SeqCst);
        CONSUME_WHEEL.store(b.consume_wheel, Ordering::SeqCst);
        self.tray_font = self.fonts.resolve(&self.settings.tray.font);
        self.bar_font = self.fonts.resolve(&self.settings.status_bar.font);
        self.hide_bar();
        self.icon_key = None;
        self.refresh_tray();
    }

    /// (Re)acquire the default playback device after startup or a device change.
    fn init_audio(&mut self) {
        if self.audio.is_none() {
            if let Ok(a) = Audio::new() {
                a.register(&self.dev_cb);
                self.audio = Some(a);
            }
        }
        let new = self.audio.as_ref().and_then(|a| a.default_endpoint());
        let same = matches!((&new, &self.endpoint), (Some(n), Some(o)) if n.id == o.id);
        if !same {
            if let Some(old) = self.endpoint.take() {
                old.unregister(&self.vol_cb);
            }
            if let Some(ep) = &new {
                ep.register(&self.vol_cb);
            }
            self.endpoint = new;
        }
        INPUT_ENABLED.store(self.endpoint.is_some(), Ordering::SeqCst);
        self.refresh_tray();
    }

    fn tray_icon_size(&self) -> u32 {
        let dpi = taskbar::tray_dpi();
        unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16) as u32 }
    }

    fn refresh_tray(&mut self) {
        match &self.endpoint {
            Some(ep) => {
                let (pct, muted) = (ep.get_volume(), ep.is_muted());
                let tip = render::tray_tooltip(&ep.name, ep.bluetooth, pct, muted);
                self.set_tray(TrayState::Volume { pct, muted }, &tip);
            }
            None => self.set_tray(TrayState::Unavailable, "Audio playback device unavailable"),
        }
    }

    fn set_tray(&mut self, state: TrayState, tip: &str) {
        if self.trayless {
            return;
        }
        let size = self.tray_icon_size();
        let key = (state, size);
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            ..Default::default()
        };
        copy_wide(&mut nid.szTip, tip);
        let mut old_icon = None;
        if self.icon_key != Some(key) || !self.tray_added {
            let pm = render::render_tray(&TrayInput {
                tray: &self.settings.tray,
                font: &self.tray_font,
                auto_size: size,
                state,
            });
            if let Some(icon) = pixmap_to_icon(&pm) {
                old_icon = Some(self.icon);
                self.icon = icon;
                self.icon_key = Some(key);
            }
        }
        nid.hIcon = self.icon;
        nid.uFlags |= NIF_ICON;
        unsafe {
            if !self.tray_added {
                if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                    self.tray_added = true;
                    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
                }
            } else {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            if let Some(old) = old_icon {
                if !old.is_invalid() {
                    let _ = DestroyIcon(old);
                }
            }
        }
    }

    fn balloon(&mut self, title: &str, text: &str) {
        if self.trayless || !self.tray_added {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn on_wheel(&mut self, up: bool, mods: usize, edge: Edge) {
        let Some(ep) = self.endpoint.as_ref() else { return };
        let (name, pct_now) = (ep.name.clone(), ep.get_volume());
        let b = self.settings.behavior.clone();
        let content;
        if mods & MOD_ALT != 0 && b.alt_precise {
            content = self.adjust_volume(up, Some(b.precise_step));
        } else if mods & MOD_CTRL != 0 && b.ctrl_mute {
            // Scroll down mutes, scroll up unmutes.
            ep.set_mute(!up);
            content = BarContent::Mute { device: name, muted: !up, pct: pct_now };
        } else if mods & MOD_SHIFT != 0 && b.shift_device {
            match self.switch_device(up, b.device_switch_wrap) {
                Some(c) => content = c,
                None => return,
            }
        } else {
            content = self.adjust_volume(up, None);
        }
        self.refresh_tray();
        if self.settings.behavior.show_status_bar {
            self.bar_edge = edge;
            self.show_bar(&content);
        }
    }

    /// Regular/precise volume step; `step` forces a step (ALT), otherwise the precise step is
    /// used below the threshold. Scrolling up unmutes; reaching 0 mutes.
    fn adjust_volume(&self, up: bool, step: Option<u32>) -> BarContent {
        let ep = self.endpoint.as_ref().unwrap();
        let b = &self.settings.behavior;
        let up = up != b.invert_scroll;
        let cur = ep.get_volume() as i32;
        let step =
            step.unwrap_or(if (cur as u32) < b.precise_threshold { b.precise_step } else { b.normal_step }) as i32;
        let new = if up { cur + step } else { cur - step }.clamp(0, 100);
        if up && ep.is_muted() {
            ep.set_mute(false);
        }
        ep.set_volume(new as u32);
        if new == 0 {
            ep.set_mute(true);
        }
        BarContent::Volume { pct: new as u32, muted: ep.is_muted() }
    }

    fn switch_device(&mut self, up: bool, wrap: bool) -> Option<BarContent> {
        let audio = self.audio.as_ref()?;
        let list = audio.devices();
        if list.is_empty() {
            return None;
        }
        let cur = list.iter().position(|d| d.is_default).unwrap_or(0) as i32;
        let n = list.len() as i32;
        let mut next = if up { cur + 1 } else { cur - 1 };
        if wrap {
            next = next.rem_euclid(n);
        } else if next < 0 || next >= n {
            next = cur;
        }
        let dev = &list[next as usize];
        if next != cur {
            let _ = audio.set_default(&dev.id);
        }
        Some(BarContent::Device { index: next as usize + 1, count: list.len(), name: dev.name.clone() })
    }

    fn show_bar(&mut self, content: &BarContent) {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let scale = taskbar::dpi_at(pt) as f32 / 96.0;
        let pm = render::render_bar(&self.settings.status_bar, &self.bar_font, scale, content);
        let (x, y) = overlay::place(
            self.bar_edge,
            pt,
            pm.width() as i32,
            pm.height() as i32,
            scale,
            taskbar::monitor_rect_at(pt),
        );
        self.overlay.show(&pm, x, y, self.settings.status_bar.opacity);
        OVERLAY_VISIBLE.store(true, Ordering::Relaxed);
        unsafe {
            SetTimer(self.hwnd, TIMER_HIDE_BAR, self.settings.behavior.auto_hide_ms.max(100), None);
        }
    }

    fn hide_bar(&mut self) {
        self.overlay.hide();
        OVERLAY_VISIBLE.store(false, Ordering::Relaxed);
    }

    /// Follow the cursor along the taskbar; hide when it leaves.
    fn on_mouse_move(&mut self) {
        if !self.overlay.visible {
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        match taskbar::taskbar_under(pt, self.settings.behavior.ignore_taskbar_visibility) {
            Some(edge) => {
                self.bar_edge = edge;
                let scale = taskbar::dpi_at(pt) as f32 / 96.0;
                let (w, h) = self.overlay.size;
                let (x, y) = overlay::place(edge, pt, w, h, scale, taskbar::monitor_rect_at(pt));
                self.overlay.move_to(x, y);
            }
            None => self.hide_bar(),
        }
    }

    fn child_alive(&mut self, kind: &str) -> bool {
        match self.children.get_mut(kind) {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn spawn_ui(&mut self, kind: &'static str, title: &str) {
        if self.child_alive(kind) && win::focus_window(title) {
            return;
        }
        match std::process::Command::new(win::exe_path()).args(["--ui", kind]).spawn() {
            Ok(c) => {
                // Pass on the foreground rights the shell gave us for the tray click.
                unsafe {
                    let _ = AllowSetForegroundWindow(c.id());
                }
                self.children.insert(kind, c);
            }
            Err(e) => self.balloon("Could not open window", &e.to_string()),
        }
    }

    /// Left-click toggles the slider. The slider closes itself when it loses focus, which
    /// happens just before this click arrives, so a very recent close counts as "was open".
    fn toggle_slider(&mut self) {
        let alive = self.child_alive("slider");
        let recently = self.slider_seen_alive.is_some_and(|t| t.elapsed() < Duration::from_millis(300));
        if alive || recently {
            if let Some(mut c) = self.children.remove("slider") {
                let _ = c.kill();
                let _ = c.wait();
            }
            self.slider_seen_alive = None;
        } else {
            self.spawn_ui("slider", ui::TITLE_SLIDER);
        }
    }

    fn poll_children(&mut self) {
        // Explorer may not be ready yet when started with Windows: keep trying to add the icon.
        if !self.trayless && !self.tray_added {
            self.tray_retry += 1;
            if self.tray_retry.is_multiple_of(20) {
                self.refresh_tray();
            }
        }
        if self.child_alive("slider") {
            self.slider_seen_alive = Some(Instant::now());
        }
        self.children.retain(|_, c| matches!(c.try_wait(), Ok(None)));
    }

    fn shutdown(&mut self) {
        unsafe {
            if self.hook_thread != 0 {
                let _ = PostThreadMessageW(self.hook_thread, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if self.tray_added {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                self.tray_added = false;
            }
        }
        if let Some(ep) = self.endpoint.take() {
            ep.unregister(&self.vol_cb);
        }
        if let Some(a) = &self.audio {
            a.unregister(&self.dev_cb);
        }
        for (_, mut c) in self.children.drain() {
            let _ = c.kill();
        }
        INPUT_ENABLED.store(false, Ordering::SeqCst);
        self.hide_bar();
    }
}

/// Build an HICON (32-bit with alpha) from a pixmap.
pub fn pixmap_to_icon(pm: &tiny_skia::Pixmap) -> Option<HICON> {
    unsafe {
        let screen = GetDC(None);
        let color = overlay::pixmap_to_dib(screen, pm, false);
        ReleaseDC(None, screen);
        let color = color?;
        let mask = CreateBitmap(pm.width() as i32, pm.height() as i32, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(color);
        let _ = DeleteObject(mask);
        icon
    }
}
