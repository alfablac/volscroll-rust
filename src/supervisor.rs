//! Keeps volscroll running. `volscroll.exe` starts as a tiny supervisor that launches the
//! real tray process (`volscroll.exe --worker`) and watches it:
//! - exit code 0 → the user chose Exit (or an update is installing): stop;
//! - [`EXIT_RESTART`] / [`EXIT_RESTART_ADMIN`] → restart (elevated for the latter);
//! - anything else (crash, killed) or no answer to messages for 30 s (hang) → start it again,
//!   unless "Keep volscroll running" is off, or it keeps failing (5 times within a minute).
//!
//! The worker is placed in a job object so it never outlives the supervisor.

use crate::settings::Settings;
use crate::{autostart, win};
use std::collections::VecDeque;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
};
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, SendMessageTimeoutW, MB_ICONERROR, MB_ICONWARNING, MB_OK, MESSAGEBOX_STYLE, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, WM_NULL,
};

/// Worker exit code: restart normally.
pub const EXIT_RESTART: i32 = 3;
/// Worker exit code: restart elevated ("Restart (Administrator)").
pub const EXIT_RESTART_ADMIN: i32 = 4;

const MAX_FAILURES: usize = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(60);
const HANG_CHECK_EVERY: Duration = Duration::from_secs(10);
const HANG_GRACE: Duration = Duration::from_secs(15);
const HANG_STRIKES: u32 = 3;

static MUTEX: AtomicIsize = AtomicIsize::new(0);

fn message_box(text: &str, flags: MESSAGEBOX_STYLE) {
    let t = win::wide(text);
    let c = win::wide("volscroll");
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), flags);
    }
}

fn acquire_mutex() -> bool {
    let name = win::wide("Local\\volscroll-rust-single-instance");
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

fn has_arg(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a.trim_start_matches('-').eq_ignore_ascii_case(name))
}

fn without(args: &[String], names: &[&str]) -> Vec<String> {
    args.iter().filter(|a| !names.iter().any(|n| has_arg(std::slice::from_ref(a), n))).cloned().collect()
}

/// Start an elevated copy (UAC prompt). Returns true if it started.
fn launch_elevated(args: &[String]) -> bool {
    let mut a = without(args, &["administrator", "updated"]);
    a.push("administrator".into());
    release_mutex();
    let ok = win::shell_execute(Some("runas"), &win::exe_path().to_string_lossy(), Some(&a.join(" ")));
    if !ok {
        acquire_mutex();
    }
    ok
}

fn create_job() -> Option<HANDLE> {
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // Kill the worker if the supervisor dies; let the worker's own children
        // (settings windows, the updater script, sndvol…) live independently.
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(job)
    }
}

/// Does the worker's main window still process messages?
fn responsive() -> Option<bool> {
    let h = win::find_window(Some(win::MAIN_CLASS), None)?;
    let mut result = 0usize;
    let r = unsafe {
        SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 5000, Some(&mut result))
    };
    Some(r.0 != 0)
}

/// Wait for the worker to exit, killing it if it hangs. Returns its exit code (or 1 if killed).
fn supervise(child: &mut std::process::Child, watch_hangs: bool) -> i32 {
    let started = Instant::now();
    let mut last_check = Instant::now();
    let mut strikes = 0;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(1),
            Ok(None) => {}
            Err(_) => return 1,
        }
        if watch_hangs && started.elapsed() > HANG_GRACE && last_check.elapsed() > HANG_CHECK_EVERY {
            last_check = Instant::now();
            match responsive() {
                Some(false) => strikes += 1,
                _ => strikes = 0,
            }
            if strikes >= HANG_STRIKES {
                let _ = child.kill();
                let _ = child.wait();
                return 1;
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn run(args: Vec<String>) {
    if !acquire_mutex() {
        message_box(
            "volscroll is already running.\n\nLook for its icon in the notification area.",
            MB_OK | MB_ICONWARNING,
        );
        std::process::exit(1);
    }
    let mut settings = Settings::load();

    // "Always on" defaults: the first launch turns on Start with Windows.
    if !settings.first_run_done {
        if !autostart::installer_decided() {
            let _ = autostart::set_enabled(true);
        }
        settings.first_run_done = true;
        let _ = settings.save();
    }
    if settings.behavior.request_admin && !win::is_admin() && !has_arg(&args, "administrator") && launch_elevated(&args)
    {
        return;
    }
    autostart::repair();
    // Come back after Windows restarts for updates (crash/hang restarts are handled below).
    unsafe {
        let _ = RegisterApplicationRestart(PCWSTR::null(), RESTART_NO_CRASH | RESTART_NO_HANG);
    }

    let job = create_job();
    let exe = win::exe_path();
    let base = without(&args, &["updated", "worker"]);
    let mut first = true;
    let mut failures: VecDeque<Instant> = VecDeque::new();
    loop {
        let mut wargs = vec!["--worker".to_string()];
        wargs.extend(base.iter().cloned());
        if first && has_arg(&args, "updated") {
            wargs.push("updated".into());
        }
        first = false;
        let mut child = match std::process::Command::new(&exe).args(&wargs).spawn() {
            Ok(c) => c,
            Err(e) => {
                message_box(&format!("volscroll couldn't start:\n{e}"), MB_OK | MB_ICONERROR);
                break;
            }
        };
        if let Some(job) = job {
            unsafe {
                let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
            }
        }
        let keep_alive = Settings::load().behavior.keep_alive;
        let code = supervise(&mut child, keep_alive);
        match code {
            0 => break,
            EXIT_RESTART => continue,
            EXIT_RESTART_ADMIN => {
                if launch_elevated(&base) {
                    break;
                }
                continue;
            }
            _ => {
                if !Settings::load().behavior.keep_alive {
                    break;
                }
                let now = Instant::now();
                failures.push_back(now);
                while failures.front().is_some_and(|t| now.duration_since(*t) > FAILURE_WINDOW) {
                    failures.pop_front();
                }
                if failures.len() >= MAX_FAILURES {
                    message_box(
                        "volscroll stopped unexpectedly several times in a row and won't be restarted again.\n\n\
                         Start it again from the Start menu. If this keeps happening, please report it at\n\
                         https://github.com/alfablac/volscroll-rust/issues",
                        MB_OK | MB_ICONERROR,
                    );
                    break;
                }
                std::thread::sleep(Duration::from_millis(500 * failures.len() as u64));
            }
        }
    }
    release_mutex();
    if let Some(job) = job {
        unsafe {
            let _ = CloseHandle(job);
        }
    }
}
