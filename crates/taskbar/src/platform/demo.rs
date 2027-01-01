//! Made-up windows and apps for screenshots (`RUSTWIN_DEMO=1`), so public
//! images never show anyone's real windows. Icons are Rustwin's own.

use super::TopWindow;
use crate::settings::Settings;
use std::path::PathBuf;

fn icon(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/icons")
        .join(format!("{name}.png"))
}

pub fn windows() -> Vec<TopWindow> {
    let w = |id, title: &str, exe: Option<PathBuf>, active, minimized| TopWindow {
        id,
        title: title.into(),
        exe,
        active,
        minimized,
    };
    vec![
        w(
            1,
            "Documents - Explorer",
            Some(app("Rustwin Explorer")),
            true,
            false,
        ),
        w(
            2,
            "Task Manager",
            Some(app("Rustwin Task Manager")),
            false,
            false,
        ),
        w(
            3,
            "Disk Usage - C:\\",
            Some(app("Rustwin Disk Usage")),
            false,
            true,
        ),
        w(4, "notes.txt - Notepad", None, false, false),
    ]
}

/// Stand-in app paths; `icon_for` draws them with Rustwin's icons.
fn app(name: &str) -> PathBuf {
    PathBuf::from(format!("/demo/{name}.app"))
}

pub fn settings() -> Settings {
    Settings {
        pinned: vec![app("Rustwin Explorer"), app("Rustwin Disk Usage")],
        ..Settings::default()
    }
}

/// Running apps and minimized windows for the macOS dock.
#[cfg(target_os = "macos")]
pub fn running() -> Vec<super::mac::RunningApp> {
    let app = |pid, name: &str, path: &str, active| super::mac::RunningApp {
        pid,
        name: name.into(),
        bundle: Some(PathBuf::from(path)),
        hidden: false,
        active,
    };
    vec![
        app(101, "Rustwin Explorer", "/demo/Rustwin Explorer.app", true),
        app(
            102,
            "Rustwin Task Manager",
            "/demo/Rustwin Task Manager.app",
            false,
        ),
        app(
            103,
            "Rustwin Disk Usage",
            "/demo/Rustwin Disk Usage.app",
            false,
        ),
    ]
}

#[cfg(target_os = "macos")]
pub fn ax_windows() -> Vec<super::mac::AxWindow> {
    let win = |pid, index, title: &str, minimized| super::mac::AxWindow {
        pid,
        index,
        title: title.into(),
        minimized,
    };
    vec![
        win(101, 0, "Documents", false),
        win(101, 1, "Pictures", true),
        win(102, 0, "Task Manager", false),
        win(103, 0, "Disk Usage", true),
    ]
}

/// In demo mode an app's "bundle" is drawn with Rustwin's matching icon.
pub fn icon_for(path: &std::path::Path) -> Option<PathBuf> {
    if !super::demo() {
        return None;
    }
    let name = path.file_stem()?.to_str()?;
    let bin = match name {
        "Rustwin Explorer" => "explorer",
        "Rustwin Task Manager" => "taskmgr",
        "Rustwin Disk Usage" => "diskusage",
        _ => return None,
    };
    Some(icon(bin))
}
