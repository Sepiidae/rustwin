//! The Start orb: a glassy blue circle with a 3×3 "apps" glyph. `t` (0..1)
//! is the hover glow; `pressed` darkens it while the menu is open.

use egui::{Color32, Painter, Pos2, Stroke, Vec2};

pub fn paint(p: &Painter, c: Pos2, r: f32, t: f32, pressed: bool) {
    for i in 0..6 {
        let a = (18.0 + 30.0 * t) as u8 / (i + 1);
        p.circle_filled(
            c,
            r + 1.0 + i as f32 * (0.6 + 0.6 * t),
            Color32::from_rgba_unmultiplied(120, 200, 255, a),
        );
    }
    let base = lerp(
        Color32::from_rgb(22, 78, 150),
        Color32::from_rgb(40, 130, 220),
        t,
    );
    let base = if pressed {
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
    let gap = r * 0.36;
    for gy in -1..=1 {
        for gx in -1..=1 {
            let dot = Pos2::new(c.x + gx as f32 * gap, c.y + gy as f32 * gap);
            p.circle_filled(dot, r * 0.095 + t * 0.6, Color32::WHITE);
        }
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
