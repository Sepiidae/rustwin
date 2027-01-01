//! taskbar.json: pinned apps, dock edge, wallpaper and shell options.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Apps pinned to the taskbar (Windows) or dock (macOS), in order.
    pub pinned: Vec<PathBuf>,
    /// macOS: which side of the screen the dock sits on.
    pub dock_edge: Edge,
    pub dock_icon_size: f32,
    /// Windows: draw the desktop (wallpaper and icons) behind all windows.
    pub show_desktop: bool,
    pub show_desktop_icons: bool,
    /// Desktop background image; `None` uses the system wallpaper.
    pub wallpaper: Option<PathBuf>,
    /// Windows: hide the system taskbar while ours runs (restored on exit).
    pub hide_system_taskbar: bool,
    /// Windows: the system taskbar's auto-hide state from before we changed
    /// it. Kept on disk so it's put back even after a crash.
    pub system_taskbar_state: Option<u32>,
    /// Windows: tapping the Windows key opens the Rustwin start menu.
    pub windows_key_opens_menu: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pinned: default_pins(),
            dock_edge: Edge::Left,
            dock_icon_size: 44.0,
            show_desktop: cfg!(windows),
            show_desktop_icons: true,
            wallpaper: None,
            hide_system_taskbar: true,
            system_taskbar_state: None,
            windows_key_opens_menu: true,
        }
    }
}

fn default_pins() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        v.extend(
            [
                "/System/Library/CoreServices/Finder.app",
                "/Applications/Safari.app",
                "/System/Applications/Utilities/Terminal.app",
                "/System/Applications/System Settings.app",
            ]
            .iter()
            .map(PathBuf::from),
        );
    } else if cfg!(windows) {
        v.extend(crate::apps::find("explorer"));
        let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        v.push(format!(r"{win}\notepad.exe").into());
        v.push(format!(r"{win}\System32\cmd.exe").into());
    }
    v.into_iter().filter(|p| p.exists()).collect()
}

fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("rustwin")
        .join("taskbar.json")
}

pub fn load() -> Settings {
    if crate::platform::demo() {
        return crate::platform::demo::settings();
    }
    std::fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) {
    if crate::platform::demo() {
        return;
    }
    let p = path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_partial_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"dock_edge":"Right"}"#).unwrap();
        assert_eq!(s.dock_edge, Edge::Right);
        assert!(s.hide_system_taskbar);
        let round: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(round.dock_edge, Edge::Right);
    }
}
