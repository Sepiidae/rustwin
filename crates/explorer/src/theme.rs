use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const SELECT: Color32 = Color32::from_rgb(204, 232, 255);
pub const SELECT_STROKE: Color32 = Color32::from_rgb(153, 209, 255);
pub const HOVER: Color32 = Color32::from_rgb(229, 243, 255);
pub const NAV_BG: Color32 = Color32::from_rgb(241, 245, 251);
pub const BAR_BOTTOM: Color32 = Color32::from_rgb(223, 233, 245);
pub const MUTED: Color32 = Color32::from_rgb(110, 110, 120);
pub const HEADER_TEXT: Color32 = Color32::from_rgb(76, 96, 122);
pub const CHEVRON: Color32 = Color32::from_rgb(90, 90, 100);
pub const CHEVRON_HOT: Color32 = Color32::from_rgb(28, 151, 234);
pub const DROP: Color32 = Color32::from_rgb(120, 180, 240);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = Color32::WHITE;
    style.visuals.selection.bg_fill = SELECT;
    style.visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(20, 60, 120));
    style.visuals.widgets.hovered.weak_bg_fill = HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, SELECT_STROKE);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
    style.spacing.item_spacing = egui::vec2(6.0, 3.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    ctx.set_global_style(style);
}
