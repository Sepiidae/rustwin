//! The Start button: a small round, always-on-top button. It lights up on
//! hover, looks pressed while the menu is open, and can be dragged anywhere.

use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2};

pub const SIZE: f32 = 56.0;

pub struct ButtonResponse {
    pub clicked: bool,
    pub hide_requested: bool,
    pub drag_finished: bool,
}

pub fn ui(ui: &mut egui::Ui, open: bool, tooltip: &str) -> ButtonResponse {
    let rect = ui.max_rect();
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let hovered = resp.hovered() || resp.is_pointer_button_down_on();
    let t = ui.ctx().animate_bool(resp.id, hovered || open);

    if resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    let p = ui.painter();
    let c = rect.center();
    let r = SIZE / 2.0 - 4.0;

    // Glow halo, grows and brightens on hover.
    for i in 0..6 {
        let a = (18.0 + 30.0 * t) as u8 / (i + 1);
        p.circle_filled(
            c,
            r + 1.0 + i as f32 * (0.6 + 0.6 * t),
            Color32::from_rgba_unmultiplied(120, 200, 255, a),
        );
    }

    // Glassy body: dark rim, blue fill, lighter top highlight.
    let base = lerp(
        Color32::from_rgb(22, 78, 150),
        Color32::from_rgb(40, 130, 220),
        t,
    );
    let base = if open {
        lerp(base, Color32::from_rgb(14, 50, 100), 0.45)
    } else {
        base
    };
    p.circle(c, r, base, Stroke::new(1.5, Color32::from_rgb(8, 28, 60)));
    p.circle_filled(
        c - Vec2::new(0.0, r * 0.35),
        r * 0.62,
        Color32::from_rgba_unmultiplied(255, 255, 255, 38 + (30.0 * t) as u8),
    );

    // Glyph: a 3×3 grid of dots, the generic "apps" symbol.
    let gap = r * 0.36;
    for gy in -1..=1 {
        for gx in -1..=1 {
            let dot = Pos2::new(c.x + gx as f32 * gap, c.y + gy as f32 * gap);
            p.circle_filled(dot, r * 0.095 + t * 0.6, Color32::WHITE);
        }
    }

    let (clicked, drag_finished, hide_requested) = (
        resp.clicked(),
        resp.drag_stopped(),
        resp.secondary_clicked(),
    );
    if !open {
        resp.on_hover_text(tooltip);
    }
    ButtonResponse {
        clicked,
        hide_requested,
        drag_finished,
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
