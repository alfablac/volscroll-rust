//! Small Win32 helpers shared by the tray process and the UI windows.

use std::path::PathBuf;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IsUserAnAdmin, ShellExecuteW, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, RegisterWindowMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOWNORMAL,
};

pub const MAIN_CLASS: &str = "volscroll_main";
/// Registered message: ask the tray process to reload `volscroll.toml`.
pub const MSG_RELOAD: &str = "volscroll.reload";
/// Registered message: ask the tray process to exit (used by the updater).
pub const MSG_QUIT: &str = "volscroll.quit";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Copy `s` into a fixed-size, NUL-terminated UTF-16 buffer (truncating).
pub fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    let mut i = 0;
    for c in s.encode_utf16() {
        if i + 1 >= N {
            break;
        }
        dst[i] = c;
        i += 1;
    }
    dst[i] = 0;
}

pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("volscroll.exe"))
}

/// ShellExecute wrapper. Returns true on success.
pub fn shell_execute(verb: Option<&str>, file: &str, params: Option<&str>) -> bool {
    let verb_w = verb.map(wide);
    let file_w = wide(file);
    let params_w = params.map(wide);
    let p = |v: &Option<Vec<u16>>| v.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null());
    unsafe {
        let r = ShellExecuteW(None, p(&verb_w), PCWSTR(file_w.as_ptr()), p(&params_w), PCWSTR::null(), SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}

pub fn open(target: &str) -> bool {
    shell_execute(Some("open"), target, None)
}

pub fn find_window(class: Option<&str>, title: Option<&str>) -> Option<HWND> {
    let c = class.map(wide);
    let t = title.map(wide);
    let p = |v: &Option<Vec<u16>>| v.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null());
    unsafe { FindWindowW(p(&c), p(&t)).ok().filter(|h| !h.is_invalid()) }
}

/// Bring an already-open window (by title) to the front. Returns false if not found.
pub fn focus_window(title: &str) -> bool {
    match find_window(None, Some(title)) {
        Some(h) => unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            true
        },
        None => false,
    }
}

pub fn registered_message(name: &str) -> u32 {
    let w = wide(name);
    unsafe { RegisterWindowMessageW(PCWSTR(w.as_ptr())) }
}

/// Post a registered message to the running tray process (if any).
pub fn notify_main(name: &str) {
    if let Some(h) = find_window(Some(MAIN_CLASS), None) {
        unsafe {
            let _ = PostMessageW(h, registered_message(name), WPARAM(0), LPARAM(0));
        }
    }
}

/// Start a child process without flashing a console window.
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(program);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Native "Open file" dialog filtered to font files.
pub fn pick_font_file() -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = wide("Font files (*.ttf; *.otf; *.ttc)");
        let spec = wide("*.ttf;*.otf;*.ttc;*.otc");
        let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }];
        dlg.SetFileTypes(&filters).ok()?;
        let title = wide("Select a font file");
        let _ = dlg.SetTitle(PCWSTR(title.as_ptr()));
        dlg.Show(None).ok()?;
        let item = dlg.GetResult().ok()?;
        let p: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Opt in to per-monitor DPI awareness (call before creating windows).
pub fn dpi_aware() {
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn reg_value(
    path: &str,
    name: &str,
    flags: windows::Win32::System::Registry::REG_ROUTINE_FLAGS,
    buf: &mut [u8],
) -> Option<usize> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER};
    let p = wide(path);
    let n = wide(name);
    let mut size = buf.len() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(p.as_ptr()),
            PCWSTR(n.as_ptr()),
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(size as usize)
}

/// Windows "Choose your app mode" setting: true when apps should be dark.
pub fn system_dark_mode() -> bool {
    use windows::Win32::System::Registry::RRF_RT_REG_DWORD;
    let mut b = [0u8; 4];
    match reg_value(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
        RRF_RT_REG_DWORD,
        &mut b,
    ) {
        Some(_) => u32::from_le_bytes(b) == 0,
        None => true,
    }
}

/// The user's accent colour, picked the way Windows 11 controls do:
/// a lighter shade on dark backgrounds, a darker one on light backgrounds.
pub fn accent_color(dark: bool) -> crate::settings::Rgb {
    use crate::settings::Rgb;
    use windows::Win32::System::Registry::{RRF_RT_REG_BINARY, RRF_RT_REG_DWORD};
    let mut pal = [0u8; 32];
    if reg_value(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentPalette",
        RRF_RT_REG_BINARY,
        &mut pal,
    ) == Some(32)
    {
        // 8 RGBA entries: Light3, Light2, Light1, Accent, Dark1, Dark2, Dark3, (unused)
        let i = if dark { 1 } else { 4 } * 4;
        return Rgb(pal[i], pal[i + 1], pal[i + 2]);
    }
    let mut b = [0u8; 4];
    if reg_value(r"Software\Microsoft\Windows\DWM", "AccentColor", RRF_RT_REG_DWORD, &mut b).is_some() {
        return Rgb(b[0], b[1], b[2]); // 0xAABBGGRR
    }
    if dark {
        Rgb(0x60, 0xCD, 0xFF)
    } else {
        Rgb(0x00, 0x5F, 0xB8)
    }
}

/// Make a window's native frame match the app: dark/light title bar, caption colour,
/// and rounded corners on Windows 11.
pub fn style_window(title: &str, dark: bool, caption: crate::settings::Rgb) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };
    let Some(h) = find_window(None, Some(title)) else { return };
    unsafe {
        let dark_v: i32 = dark as i32;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_v as *const _ as *const _, 4);
        let color = COLORREF(caption.0 as u32 | (caption.1 as u32) << 8 | (caption.2 as u32) << 16);
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &color as *const _ as *const _, 4);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as *const _, 4);
    }
}
