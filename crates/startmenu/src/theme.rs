use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const LEFT_BG: Color32 = Color32::from_rgb(255, 255, 255);
pub const RIGHT_TOP: Color32 = Color32::from_rgb(28, 58, 102);
pub const RIGHT_BOTTOM: Color32 = Color32::from_rgb(12, 30, 60);
pub const BORDER: Color32 = Color32::from_rgb(10, 22, 44);
pub const HOVER: Color32 = Color32::from_rgb(221, 236, 253);
pub const HOVER_STROKE: Color32 = Color32::from_rgb(125, 162, 206);
pub const RIGHT_HOVER: Color32 = Color32::from_rgba_premultiplied(60, 90, 130, 120);
pub const TEXT: Color32 = Color32::from_rgb(20, 20, 20);
pub const MUTED: Color32 = Color32::from_rgb(100, 110, 125);
pub const RIGHT_TEXT: Color32 = Color32::from_rgb(240, 244, 250);
pub const SHUTDOWN: Color32 = Color32::from_rgb(52, 84, 128);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.widgets.hovered.weak_bg_fill = HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, HOVER_STROKE);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    style.visuals.selection.bg_fill = HOVER;
    style.visuals.selection.stroke = Stroke::new(1.0, HOVER_STROKE);
    style.spacing.item_spacing = egui::vec2(4.0, 2.0);
    ctx.set_global_style(style);
}

/// Stable per-name colour for the letter tile used as an app icon.
pub fn tile_color(name: &str) -> Color32 {
    let h = name.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    let hue = (h % 360) as f32 / 360.0;
    egui::ecolor::Hsva::new(hue, 0.55, 0.80, 1.0).into()
}
