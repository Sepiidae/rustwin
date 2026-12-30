//! Light Windows 7 look, with the macOS system font and accent colour.

use eframe::egui::{self, Color32, CornerRadius, Stroke};

const WIN_HOVER: Color32 = Color32::from_rgb(221, 236, 253);
const WIN_HOVER_STROKE: Color32 = Color32::from_rgb(125, 162, 206);

/// Selection highlight: the macOS accent colour, or Windows 7's pale blue.
pub fn hover() -> Color32 {
    shell_ui::look::accent().map_or(WIN_HOVER, |a| shell_ui::look::tint(a, 0.18))
}
pub fn hover_stroke() -> Color32 {
    shell_ui::look::accent().map_or(WIN_HOVER_STROKE, |a| shell_ui::look::tint(a, 0.55))
}

pub fn apply(ctx: &egui::Context) {
    shell_ui::look::use_system_font(ctx);
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.widgets.hovered.weak_bg_fill = hover();
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, hover_stroke());
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    style.visuals.selection.bg_fill = hover();
    style.visuals.selection.stroke = Stroke::new(1.0, hover_stroke());
    ctx.set_global_style(style);
}
