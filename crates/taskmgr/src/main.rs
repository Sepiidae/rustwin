//! rustwin Task Manager: running applications, every process with its CPU,
//! memory and disk use, and live performance graphs, Windows 7 style.
//!
//!   taskmgr
//!
//! Dev aids: RUSTWIN_DEMO=1 (made-up processes), RUSTWIN_TAB=applications|
//! processes|performance, RUSTWIN_SCREENSHOT=out.png.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod apps;
mod diskio;
mod fmt;
mod graph;
mod sampler;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    let screenshot = std::env::var_os("RUSTWIN_SCREENSHOT").is_some();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(app_icon())
            .with_title("Task Manager")
            .with_inner_size([720.0, 640.0])
            .with_min_inner_size([480.0, 420.0])
            .with_window_level(if screenshot {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }),
        ..Default::default()
    };
    eframe::run_native(
        "rustwin-taskmgr",
        options,
        Box::new(|cc| Ok(Box::new(app::TaskMgr::new(cc)))),
    )
}

/// The window icon (taskbar, Alt+Tab, Dock when not run from the .app).
fn app_icon() -> std::sync::Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/icons/taskmgr.png");
    std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
}
