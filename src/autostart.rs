//! "Start with Windows": a value under HKCU\Software\Microsoft\Windows\CurrentVersion\Run.

use crate::win::{exe_path, wide};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "volscroll";

fn command_line() -> String {
    format!("\"{}\"", exe_path().display())
}

/// Current Run entry, if any.
pub fn registered_command() -> Option<String> {
    let key = wide(RUN_KEY);
    let val = wide(VALUE);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(crate::win::from_wide(&buf))
}

pub fn is_enabled() -> bool {
    registered_command().is_some()
}

pub fn set_enabled(enable: bool) -> windows::core::Result<()> {
    let key_w = wide(RUN_KEY);
    let val_w = wide(VALUE);
    unsafe {
        if enable {
            let mut key = HKEY::default();
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(key_w.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
            .ok()?;
            let data = wide(&command_line());
            let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
            let r = RegSetValueExW(key, PCWSTR(val_w.as_ptr()), 0, REG_SZ, Some(bytes));
            let _ = RegCloseKey(key);
            r.ok()
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key_w.as_ptr()), PCWSTR(val_w.as_ptr()));
            if r.0 == 2 {
                Ok(()) // ERROR_FILE_NOT_FOUND: already off
            } else {
                r.ok()
            }
        }
    }
}

/// True when the installer already asked the user about starting with Windows
/// (so the app's first launch shouldn't decide for them).
pub fn installer_decided() -> bool {
    use windows::Win32::System::Registry::RRF_RT_REG_DWORD;
    let key = wide(r"Software\volscroll");
    let val = wide("InstallerHandledStartup");
    let mut data = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_ok()
    }
}

/// If autostart is on but points at an old location (exe moved/updated), point it here.
pub fn repair() {
    if let Some(cmd) = registered_command() {
        if !cmd.eq_ignore_ascii_case(&command_line()) {
            let _ = set_enabled(true);
        }
    }
}
