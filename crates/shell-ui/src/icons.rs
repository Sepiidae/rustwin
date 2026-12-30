//! Vector glyphs for file types, drawn instantly while real icons load (and
//! used where the OS has none).

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2,
};
use shell_core::filekind::Kind;

/// Paint the glyph for `kind` filling `rect` (square works best).
pub fn paint_kind(p: &Painter, rect: Rect, kind: Kind, ext: &str) {
    match kind {
        Kind::Folder => folder(p, rect),
        Kind::App => app(p, rect),
        _ => page(p, rect, kind, ext),
    }
}

fn folder(p: &Painter, r: Rect) {
    let w = r.width();
    let back = Color32::from_rgb(222, 170, 58);
    let front_top = Color32::from_rgb(255, 214, 102);
    let front_bot = Color32::from_rgb(240, 186, 70);
    let body = Rect::from_min_max(
        pos2(r.left() + w * 0.06, r.top() + w * 0.24),
        pos2(r.right() - w * 0.06, r.bottom() - w * 0.12),
    );
    let tab = Rect::from_min_size(
        pos2(body.left(), body.top() - w * 0.08),
        vec2(w * 0.36, w * 0.12),
    );
    p.rect_filled(tab, CornerRadius::same((w * 0.04) as u8), back);
    p.rect_filled(body, CornerRadius::same((w * 0.05) as u8), back);
    let front = Rect::from_min_max(pos2(body.left(), body.top() + w * 0.1), body.max);
    gradient(p, front, front_top, front_bot);
    p.rect_stroke(
        front,
        CornerRadius::same((w * 0.05) as u8),
        Stroke::new(1.0, Color32::from_rgb(196, 140, 40)),
        egui::StrokeKind::Inside,
    );
}

fn app(p: &Painter, r: Rect) {
    let inner = r.shrink(r.width() * 0.1);
    gradient(
        p,
        inner,
        Color32::from_rgb(90, 160, 240),
        Color32::from_rgb(30, 90, 190),
    );
    let c = inner.center();
    let s = inner.width() * 0.18;
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        p.rect_filled(
            Rect::from_center_size(c + vec2(dx * s * 0.7, dy * s * 0.7), Vec2::splat(s)),
            2.0,
            Color32::WHITE,
        );
    }
}

fn page(p: &Painter, r: Rect, kind: Kind, ext: &str) {
    let w = r.width();
    let page = Rect::from_min_max(
        pos2(r.left() + w * 0.18, r.top() + w * 0.06),
        pos2(r.right() - w * 0.18, r.bottom() - w * 0.06),
    );
    let fold = w * 0.18;
    let pts = vec![
        page.left_top(),
        pos2(page.right() - fold, page.top()),
        pos2(page.right(), page.top() + fold),
        page.right_bottom(),
        page.left_bottom(),
    ];
    p.add(Shape::convex_polygon(
        pts,
        Color32::WHITE,
        Stroke::new(1.0, Color32::from_gray(150)),
    ));
    p.add(Shape::convex_polygon(
        vec![
            pos2(page.right() - fold, page.top()),
            pos2(page.right() - fold, page.top() + fold),
            pos2(page.right(), page.top() + fold),
        ],
        Color32::from_gray(225),
        Stroke::new(1.0, Color32::from_gray(150)),
    ));

    let color = accent(kind);
    // Coloured band with the extension, like a label on the page.
    let band = Rect::from_min_max(
        pos2(page.left(), page.bottom() - w * 0.3),
        pos2(page.right(), page.bottom() - w * 0.1),
    );
    p.rect_filled(band, 0.0, color);
    if w >= 28.0 && !ext.is_empty() {
        let label: String = ext.chars().take(4).collect::<String>().to_uppercase();
        p.text(
            band.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional((w * 0.15).max(7.0)),
            Color32::WHITE,
        );
    }
    // A few "text lines" for documents.
    if matches!(
        kind,
        Kind::Text | Kind::Code | Kind::Document | Kind::Pdf | Kind::Other
    ) && w >= 24.0
    {
        for i in 0..3 {
            let y = page.top() + w * (0.2 + 0.1 * i as f32);
            p.line_segment(
                [
                    pos2(page.left() + w * 0.08, y),
                    pos2(page.right() - w * 0.14, y),
                ],
                Stroke::new(1.0, Color32::from_gray(190)),
            );
        }
    }
    if kind == Kind::Shortcut {
        let a = Rect::from_min_size(
            pos2(page.left(), page.bottom() - w * 0.28),
            Vec2::splat(w * 0.28),
        );
        p.rect_filled(a, 2.0, Color32::WHITE);
        p.rect_stroke(
            a,
            2.0,
            Stroke::new(1.0, Color32::from_gray(120)),
            egui::StrokeKind::Inside,
        );
        p.arrow(
            a.left_bottom() + vec2(a.width() * 0.25, -a.height() * 0.25),
            vec2(a.width() * 0.45, -a.height() * 0.45),
            Stroke::new(1.5, Color32::from_rgb(30, 90, 190)),
        );
    }
}

/// Signature colour per kind.
pub fn accent(kind: Kind) -> Color32 {
    match kind {
        Kind::Image => Color32::from_rgb(46, 160, 90),
        Kind::Video => Color32::from_rgb(140, 70, 190),
        Kind::Audio => Color32::from_rgb(235, 130, 30),
        Kind::Text => Color32::from_rgb(120, 130, 140),
        Kind::Code => Color32::from_rgb(40, 110, 200),
        Kind::Document => Color32::from_rgb(40, 90, 180),
        Kind::Spreadsheet => Color32::from_rgb(30, 130, 70),
        Kind::Presentation => Color32::from_rgb(210, 80, 40),
        Kind::Pdf => Color32::from_rgb(200, 40, 40),
        Kind::Archive => Color32::from_rgb(150, 110, 60),
        Kind::Executable | Kind::App => Color32::from_rgb(60, 90, 140),
        Kind::Shortcut => Color32::from_rgb(90, 110, 140),
        Kind::Folder => Color32::from_rgb(222, 170, 58),
        Kind::Other => Color32::from_rgb(140, 140, 150),
    }
}

/// A rounded tile with the first letter of `name`, coloured by a hash of it.
pub fn letter_tile(p: &Painter, rect: Rect, name: &str) {
    let h = name.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    let color: Color32 = egui::ecolor::Hsva::new((h % 360) as f32 / 360.0, 0.55, 0.8, 1.0).into();
    p.rect_filled(rect, rect.width() * 0.18, color);
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(rect.width() * 0.58),
        Color32::WHITE,
    );
}

/// Vertical two-colour gradient.
pub fn gradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}

/// Centre a square of `size` in `r`.
pub fn square_in(r: Rect, size: f32) -> Rect {
    Rect::from_center_size(r.center(), Vec2::splat(size.min(r.width()).min(r.height())))
}

pub fn center_top(r: Rect, size: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(r.center().x - size / 2.0, r.top()),
        Vec2::splat(size),
    )
}
