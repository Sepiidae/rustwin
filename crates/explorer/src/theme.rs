use eframe::egui::{self, Color32, CornerRadius, Stroke};

const WIN_SELECT: Color32 = Color32::from_rgb(204, 232, 255);
const WIN_SELECT_STROKE: Color32 = Color32::from_rgb(153, 209, 255);
const WIN_HOVER: Color32 = Color32::from_rgb(229, 243, 255);
pub const NAV_BG: Color32 = Color32::from_rgb(241, 245, 251);
pub const BAR_BOTTOM: Color32 = Color32::from_rgb(223, 233, 245);
pub const MUTED: Color32 = Color32::from_rgb(110, 110, 120);
pub const HEADER_TEXT: Color32 = Color32::from_rgb(76, 96, 122);
pub const CHEVRON: Color32 = Color32::from_rgb(90, 90, 100);
const WIN_CHEVRON_HOT: Color32 = Color32::from_rgb(28, 151, 234);
const WIN_DROP: Color32 = Color32::from_rgb(120, 180, 240);

// Highlights follow the macOS accent colour; elsewhere the Windows 7 blues.
fn accent_or(amount: f32, win: Color32) -> Color32 {
    shell_ui::look::accent().map_or(win, |a| shell_ui::look::tint(a, amount))
}
pub fn select() -> Color32 {
    accent_or(0.25, WIN_SELECT)
}
pub fn select_stroke() -> Color32 {
    accent_or(0.5, WIN_SELECT_STROKE)
}
pub fn hover() -> Color32 {
    accent_or(0.1, WIN_HOVER)
}
pub fn chevron_hot() -> Color32 {
    accent_or(1.0, WIN_CHEVRON_HOT)
}
pub fn drop() -> Color32 {
    accent_or(0.6, WIN_DROP)
}

pub fn apply(ctx: &egui::Context) {
    shell_ui::look::use_system_font(ctx);
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = Color32::WHITE;
    style.visuals.selection.bg_fill = select();
    style.visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(20, 60, 120));
    style.visuals.widgets.hovered.weak_bg_fill = hover();
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, select_stroke());
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
    style.spacing.item_spacing = egui::vec2(6.0, 3.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    ctx.set_global_style(style);
}
