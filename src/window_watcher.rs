use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use crate::app_state::AppState;

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::ProcessStatus::GetModuleBaseNameW;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    pub fn foreground_process_name() -> Option<String> {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return None;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 260];
            let len = GetModuleBaseNameW(handle, None, &mut buf);
            if len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn foreground_process_name() -> Option<String> {
        None
    }
}

/// Polls the foreground window at a modest interval and flips
/// `recording_active` when a whitelisted game executable is focused.
/// A production build should replace this poll with `SetWinEventHook`
/// (EVENT_SYSTEM_FOREGROUND) to be fully event-driven and shave off
/// even this small poll cost — left as polling here for portability
/// and to keep this file understandable as a first working version.
pub fn run(state: Arc<AppState>) {
    loop {
        if state.shutdown_requested.load(Ordering::SeqCst) {
            break;
        }

        if let Some(name) = win::foreground_process_name() {
            let is_game = {
                let cfg = state.config.read().unwrap();
                cfg.game_whitelist
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&name))
            };
            state.recording_active.store(is_game, Ordering::SeqCst);
        }

        std::thread::sleep(Duration::from_millis(1000));
    }
}
