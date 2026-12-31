//! rustwin Disk Usage: where a disk's space and inodes went, folder by
//! folder, as a sortable tree, a list of file types, and a treemap or
//! sunburst.
//!
//!   diskusage [FOLDER]        (default: your home folder)
//!
//! Dev aids: RUSTWIN_DEMO=1 (a made-up home folder), RUSTWIN_VIEW=treemap|
//! sunburst, RUSTWIN_METRIC=size|items, RUSTWIN_SCREENSHOT=out.png.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod demo;
mod fmt;
mod scan;
mod sunburst;
mod theme;
mod treemap;
mod volume;

use eframe::egui;

fn main() -> eframe::Result {
    let screenshot = std::env::var_os("RUSTWIN_SCREENSHOT").is_some();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(app_icon())
            .with_title("Disk Usage")
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([640.0, 480.0])
            .with_window_level(if screenshot {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }),
        ..Default::default()
    };
    eframe::run_native(
        "rustwin-diskusage",
        options,
        Box::new(|cc| Ok(Box::new(app::DiskUsage::new(cc)))),
    )
}

/// The window icon (taskbar, Alt+Tab, Dock when not run from the .app).
fn app_icon() -> std::sync::Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/icons/diskusage.png");
    std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
}
