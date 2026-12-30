//! The Applications tab's list: programs with windows, as the user sees them
//! in the Dock (macOS) or the taskbar (Windows). Call from the UI thread.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct AppWin {
    pub pid: u32,
    pub title: String,
    /// The bundle or executable, for its icon.
    pub path: Option<PathBuf>,
    /// The window to switch to or close (Windows: an HWND).
    pub handle: isize,
}

/// Made-up apps for screenshots, matching the demo processes.
pub fn demo() -> Vec<AppWin> {
    [
        "Calendar",
        "Mail",
        "Music",
        "Photos",
        "Terminal",
        "Text Editor",
    ]
    .iter()
    .enumerate()
    .map(|(i, t)| AppWin {
        pid: 0,
        title: (*t).into(),
        path: None,
        handle: i as isize,
    })
    .collect()
}

pub use imp::{close, list, switch_to};

#[cfg(target_os = "macos")]
mod imp {
    use super::AppWin;
    use objc2_app_kit::{
        NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
        NSWorkspace,
    };

    pub fn list() -> Vec<AppWin> {
        let me = std::process::id();
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        let mut out: Vec<AppWin> = apps
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter(|a| a.processIdentifier() as u32 != me)
            .map(|a| AppWin {
                pid: a.processIdentifier() as u32,
                title: a.localizedName().map(|n| n.to_string()).unwrap_or_default(),
                path: a.bundleURL().and_then(|u| u.to_file_path()),
                handle: a.processIdentifier() as isize,
            })
            .collect();
        out.sort_by_key(|a| a.title.to_lowercase());
        out
    }

    fn app(a: &AppWin) -> Option<objc2::rc::Retained<NSRunningApplication>> {
        NSRunningApplication::runningApplicationWithProcessIdentifier(a.pid as i32)
    }

    pub fn switch_to(a: &AppWin) -> bool {
        app(a).is_some_and(|r| {
            r.unhide();
            r.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows)
        })
    }

    /// Asks the app to quit, as its own Quit command would (it may ask to save).
    pub fn close(a: &AppWin) -> bool {
        app(a).is_some_and(|r| r.terminate())
    }
}

#[cfg(windows)]
mod imp {
    use super::AppWin;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE,
        SetForegroundWindow, ShowWindow, WM_CLOSE, WS_EX_TOOLWINDOW,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the Vec passed to EnumWindows below, alive for the call.
        let out = unsafe { &mut *(out.0 as *mut Vec<AppWin>) };
        unsafe {
            let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if IsWindowVisible(hwnd).as_bool() && !tool && !owned {
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
                if n > 0 {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid != std::process::id() {
                        out.push(AppWin {
                            pid,
                            title: String::from_utf16_lossy(&buf[..n]),
                            path: None,
                            handle: hwnd.0 as isize,
                        });
                    }
                }
            }
        }
        BOOL(1)
    }

    pub fn list() -> Vec<AppWin> {
        let mut out: Vec<AppWin> = Vec::new();
        // SAFETY: the callback only runs during this call.
        let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize)) };
        out.sort_by_key(|a| a.title.to_lowercase());
        out
    }

    pub fn switch_to(a: &AppWin) -> bool {
        let hwnd = HWND(a.handle as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd).as_bool()
        }
    }

    /// Asks the window to close, as its close button would.
    pub fn close(a: &AppWin) -> bool {
        let hwnd = HWND(a.handle as *mut _);
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::AppWin;
    pub fn list() -> Vec<AppWin> {
        Vec::new()
    }
    pub fn switch_to(_: &AppWin) -> bool {
        false
    }
    pub fn close(_: &AppWin) -> bool {
        false
    }
}
