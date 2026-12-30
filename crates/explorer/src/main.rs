//! rustwin Explorer: a Windows 7–style file manager. Parallel copies, previews,
//! Details/List/Icons/Tiles views. Renders natively with egui (no WebView).
//!
//!   explorer [folder]

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod layout;
mod listing;
mod menubar;
mod ops;
mod places;
mod preview;
mod properties;
mod theme;
mod views;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let start = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"));
    // Screenshot runs stay on top: macOS stops drawing windows that are
    // covered, and a window opened from the background may start covered.
    let screenshot = ["RUSTWIN_SCREENSHOT", "RUSTWIN_SCREENSHOT_PROPS"]
        .iter()
        .any(|v| std::env::var_os(v).is_some());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(app_icon())
            .with_title("Explorer")
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([560.0, 360.0])
            .with_drag_and_drop(true)
            .with_window_level(if screenshot {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }),
        ..Default::default()
    };
    eframe::run_native(
        "rustwin-explorer",
        options,
        Box::new(move |cc| Ok(Box::new(app::Explorer::new(cc, start)))),
    )
}

/// The window icon (taskbar, Alt+Tab, Dock when not run from the .app).
fn app_icon() -> std::sync::Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/icons/explorer.png");
    std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
}
