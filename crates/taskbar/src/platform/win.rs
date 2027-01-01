//! Windows: open windows, the Windows key, screen space and the system taskbar.

use super::TopWindow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

fn hwnd(id: isize) -> HWND {
    HWND(id as *mut _)
}

// ----- open windows ----------------------------------------------------------

pub fn windows() -> Vec<TopWindow> {
    let mut out: Vec<TopWindow> = Vec::new();
    // SAFETY: EnumWindows calls back synchronously with a pointer to `out`.
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut out as *mut _ as isize));
    }
    let fg = unsafe { GetForegroundWindow() };
    for w in &mut out {
        w.active = w.id == fg.0 as isize;
    }
    // EnumWindows goes front to back; a taskbar keeps a stable order instead.
    out.sort_by_key(|w| w.id);
    out
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut Vec passed by `windows()`.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<TopWindow>) };
    if let Some(w) = unsafe { describe(hwnd) } {
        out.push(w);
    }
    BOOL(1)
}

/// A window belongs on the taskbar if it's visible, titled, unowned, not a
/// tool window, not cloaked (hidden UWP/virtual-desktop windows) and not ours.
unsafe fn describe(hwnd: HWND) -> Option<TopWindow> {
    // SAFETY: read-only queries on a handle EnumWindows gave us.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let app_window = ex & WS_EX_APPWINDOW.0 != 0;
        if (ex & WS_EX_TOOLWINDOW.0 != 0 || owned) && !app_window {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return None;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        Some(TopWindow {
            id: hwnd.0 as isize,
            title,
            exe: exe_path(pid),
            active: false,
            minimized: IsIconic(hwnd).as_bool(),
        })
    }
}

fn exe_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: the handle is closed before returning.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Taskbar-button behaviour: restore and activate, or minimize if it's
/// already the active window.
pub fn activate_or_minimize(id: isize) {
    let h = hwnd(id);
    // SAFETY: window-management calls on a handle we enumerated.
    unsafe {
        if GetForegroundWindow() == h && !IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_MINIMIZE);
        } else {
            restore(id);
        }
    }
}

pub fn minimize(id: isize) {
    // SAFETY: as above.
    unsafe {
        let _ = ShowWindow(hwnd(id), SW_MINIMIZE);
    }
}

pub fn restore(id: isize) {
    let h = hwnd(id);
    // SAFETY: as above. We just had the user's click, so Windows lets us
    // bring another program's window to the front.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

pub fn close(id: isize) {
    // SAFETY: WM_CLOSE asks politely, like the window's own close button.
    unsafe {
        let _ = PostMessageW(Some(hwnd(id)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Windows minimized by the last "Show desktop", to bring back on the next.
static SHOWN_DESKTOP: Mutex<Vec<isize>> = Mutex::new(Vec::new());

pub fn show_desktop(windows: &[TopWindow]) {
    let mut last = SHOWN_DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    let showing: Vec<isize> = windows
        .iter()
        .filter(|w| !w.minimized)
        .map(|w| w.id)
        .collect();
    if showing.is_empty() && !last.is_empty() {
        for &id in last.iter() {
            // SAFETY: restoring windows we minimized.
            unsafe {
                let _ = ShowWindow(hwnd(id), SW_RESTORE);
            }
        }
        last.clear();
    } else {
        for &id in &showing {
            minimize(id);
        }
        *last = showing;
    }
}

pub fn system_wallpaper() -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    // SAFETY: the buffer is larger than MAX_PATH.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
    p.exists().then_some(p)
}

/// Keep our own bar from taking focus when clicked, so the window you were
/// using stays active (and clicking its button minimizes it).
pub fn make_no_activate(id: isize) {
    // SAFETY: adjusting the extended style of our own window.
    unsafe {
        let h = hwnd(id);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let want = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize;
        if ex != want {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Is the active window another program's full-screen window (a video, a
/// game, a presentation)? The taskbar steps back behind those, like Windows'.
pub fn foreground_is_fullscreen() -> bool {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    // SAFETY: read-only queries on the foreground window.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }
        // The shell's own desktop windows cover the screen too.
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(fg, &mut rect).is_err() {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
    }
}

/// Keep our bar above other windows, or let it drop behind them.
pub fn set_topmost(id: isize, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: changing only the z-order of our own window.
    unsafe {
        let _ = SetWindowPos(
            hwnd(id),
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

// ----- the system taskbar -----------------------------------------------------

/// The shell's taskbars: the main one and one per extra monitor.
fn system_taskbars() -> Vec<HWND> {
    let mut v = Vec::new();
    // SAFETY: FindWindow(Ex)W with constant class names.
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            v.push(h);
        }
        let mut after = None;
        while let Ok(h) = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
            v.push(h);
            after = Some(h);
        }
    }
    v
}

fn appbar_state(tray: HWND) -> u32 {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        ..Default::default()
    };
    // SAFETY: a fully initialised APPBARDATA.
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 }
}

fn set_appbar_state(tray: HWND, state: u32) {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    // SAFETY: as above.
    unsafe {
        SHAppBarMessage(ABM_SETSTATE, &mut data);
    }
}

/// The system taskbar's auto-hide state, to put back later.
pub fn system_taskbar_state() -> Option<u32> {
    system_taskbars().first().map(|&t| appbar_state(t))
}

/// Hide the system taskbar. It's switched to auto-hide too, so it stops
/// reserving the bottom of the screen for itself.
pub fn hide_system_taskbar() {
    let bars = system_taskbars();
    if let Some(&main) = bars.first()
        && appbar_state(main) & ABS_AUTOHIDE == 0
    {
        set_appbar_state(main, appbar_state(main) | ABS_AUTOHIDE);
    }
    for h in bars {
        // SAFETY: hiding the shell's taskbar windows.
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
}

/// Show the system taskbar again with its original auto-hide state.
pub fn restore_system_taskbar(state: Option<u32>) {
    let bars = system_taskbars();
    if let (Some(&main), Some(state)) = (bars.first(), state) {
        set_appbar_state(main, state);
    }
    for h in bars {
        // SAFETY: showing the shell's taskbar windows.
        unsafe {
            let _ = ShowWindow(h, SW_SHOW);
        }
    }
}

// ----- reserve screen space (AppBar) ------------------------------------------

/// Registers our taskbar as an AppBar so maximized windows stop above it.
pub struct AppBar {
    data: APPBARDATA,
}

impl AppBar {
    /// Reserve `height_px` at the bottom of a `width_px`×`screen_h_px`
    /// screen; returns the bar and the rectangle (pixels) it should occupy.
    pub fn register(id: isize, width_px: i32, screen_h_px: i32, height_px: i32) -> (Self, RECT) {
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd(id),
            uEdge: ABE_BOTTOM,
            ..Default::default()
        };
        // SAFETY: APPBARDATA is fully initialised for our window.
        unsafe {
            SHAppBarMessage(ABM_NEW, &mut data);
            data.rc = RECT {
                left: 0,
                top: screen_h_px - height_px,
                right: width_px,
                bottom: screen_h_px,
            };
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            data.rc.top = data.rc.bottom - height_px;
            SHAppBarMessage(ABM_SETPOS, &mut data);
        }
        let rc = data.rc;
        (Self { data }, rc)
    }
}

impl Drop for AppBar {
    fn drop(&mut self) {
        // SAFETY: unregistering the bar we registered.
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut self.data);
        }
    }
}

// ----- the Windows key opens our start menu -----------------------------------

static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static COMBO: AtomicBool = AtomicBool::new(false);
static TAPPED: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(true);
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Install a low-level keyboard hook: tapping the Windows key on its own
/// opens our menu instead of the system's. Win+E, Win+R etc. still work.
/// Call on the UI thread (it runs the message loop the hook needs).
pub fn hook_windows_key(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(wake));
    // SAFETY: a global hook with our module handle; the callback only
    // touches atomics and the wake function.
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let _ = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(module.into()), 0);
    }
}

/// Turn the Windows-key takeover on or off (the hook stays installed).
pub fn set_windows_key_enabled(on: bool) {
    ENABLED.store(on, Ordering::Release);
}

/// True once after each lone tap of the Windows key.
pub fn windows_key_tapped() -> bool {
    TAPPED.swap(false, Ordering::AcqRel)
}

const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
/// An unassigned virtual key: pressing it "uses" the Windows key, so the
/// system Start menu doesn't open when it's released.
const VK_UNASSIGNED: u16 = 0xE8;

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: for HC_ACTION, lparam points at a KBDLLHOOKSTRUCT.
    unsafe {
        if code == HC_ACTION as i32 && ENABLED.load(Ordering::Acquire) {
            let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let is_win = k.vkCode == VK_LWIN || k.vkCode == VK_RWIN;
            if !injected {
                if is_win && down {
                    if !WIN_DOWN.swap(true, Ordering::AcqRel) {
                        COMBO.store(false, Ordering::Release);
                    }
                } else if !is_win && down && WIN_DOWN.load(Ordering::Acquire) {
                    COMBO.store(true, Ordering::Release);
                } else if is_win && !down {
                    WIN_DOWN.store(false, Ordering::Release);
                    if !COMBO.load(Ordering::Acquire) {
                        tap_unassigned_key();
                        TAPPED.store(true, Ordering::Release);
                        if let Some(wake) = WAKE.get() {
                            wake();
                        }
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

fn tap_unassigned_key() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(VK_UNASSIGNED),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [key(Default::default()), key(KEYEVENTF_KEYUP)];
    // SAFETY: two well-formed keyboard INPUTs.
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn enumerates_without_crashing() {
        // CI runners may have no visible windows; this exercises the FFI.
        let _ = super::windows();
        let _ = super::system_wallpaper();
        let _ = super::system_taskbar_state();
    }
}
