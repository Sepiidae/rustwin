//! OS integration.
//!
//! Windows (`win`): the open windows for the taskbar, switching/minimizing/
//! closing them, the Windows-key hook, reserving screen space, hiding the
//! system taskbar, the wallpaper.
//!
//! macOS (`mac`): running apps, activating/hiding them, and their windows
//! (including minimized ones) through the Accessibility API.
//!
//! `RUSTWIN_DEMO=1` swaps in made-up data (`demo`) for screenshots.

use std::path::PathBuf;

pub mod demo;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(windows)]
pub mod win;

/// A top-level window, as shown on the taskbar.
#[derive(Debug, Clone, PartialEq)]
pub struct TopWindow {
    pub id: isize,
    pub title: String,
    /// The program that owns it (for its icon and for pinning).
    pub exe: Option<PathBuf>,
    pub active: bool,
    pub minimized: bool,
}

pub fn demo() -> bool {
    std::env::var_os("RUSTWIN_DEMO").is_some()
}

/// The windows that belong on the taskbar, in creation order.
pub fn windows() -> Vec<TopWindow> {
    if demo() {
        return demo::windows();
    }
    #[cfg(windows)]
    return win::windows();
    #[cfg(not(windows))]
    Vec::new()
}

/// What a click on a taskbar button does: bring the window up, or minimize
/// it if it's already the active one.
pub fn activate_or_minimize(_id: isize) {
    #[cfg(windows)]
    if !demo() {
        win::activate_or_minimize(_id);
    }
}

pub fn minimize(_id: isize) {
    #[cfg(windows)]
    if !demo() {
        win::minimize(_id);
    }
}

pub fn restore(_id: isize) {
    #[cfg(windows)]
    if !demo() {
        win::restore(_id);
    }
}

/// Ask the window to close, as its close button would.
pub fn close(_id: isize) {
    #[cfg(windows)]
    if !demo() {
        win::close(_id);
    }
}

/// Minimize everything (or bring it all back if nothing is showing).
pub fn show_desktop(_windows: &[TopWindow]) {
    #[cfg(windows)]
    if !demo() {
        win::show_desktop(_windows);
    }
}

/// The system's desktop picture, if we can find it.
pub fn system_wallpaper() -> Option<PathBuf> {
    #[cfg(windows)]
    return win::system_wallpaper();
    #[cfg(not(windows))]
    None
}
