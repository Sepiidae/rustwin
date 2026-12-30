//! Windows 7–style meters: green lines on a black grid that scrolls left as
//! samples arrive, and a segmented bar gauge.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::collections::VecDeque;

pub const BG: Color32 = Color32::BLACK;
pub const GRID: Color32 = Color32::from_rgb(0, 128, 64);
pub const LINE: Color32 = Color32::from_rgb(0, 255, 0);
pub const LINE2: Color32 = Color32::from_rgb(255, 210, 0);
const FILL: Color32 = Color32::from_rgba_premultiplied(0, 70, 0, 160);
const DIM: Color32 = Color32::from_rgb(0, 70, 30);
const CELL: f32 = 12.0;

/// How many samples a graph shows.
pub const SAMPLES: usize = 60;

/// Keeps the last [`SAMPLES`] values.
#[derive(Default, Clone)]
pub struct Series(pub VecDeque<f32>);

impl Series {
    pub fn push(&mut self, v: f32) {
        if self.0.len() == SAMPLES {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }
    pub fn max(&self) -> f32 {
        self.0.iter().copied().fold(0.0, f32::max)
    }
}

/// A history graph. `lines` are (values, colour); each value is scaled by
/// `top` (the value at the top edge). `tick` scrolls the grid.
pub fn history(ui: &mut egui::Ui, size: Vec2, lines: &[(&Series, Color32)], top: f32, tick: u64) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, BG);
    let grid = Stroke::new(1.0, GRID);
    let mut y = rect.top();
    while y <= rect.bottom() {
        p.hline(rect.x_range(), y.round() + 0.5, grid);
        y += CELL;
    }
    // Vertical lines move one step left per sample, like Windows 7's.
    let step = rect.width() / (SAMPLES - 1) as f32;
    let shift = (tick as f32 * step) % CELL;
    let mut x = rect.right() - shift;
    while x >= rect.left() {
        p.vline(x.round() + 0.5, rect.y_range(), grid);
        x -= CELL;
    }
    let top = top.max(f32::EPSILON);
    for (i, (series, color)) in lines.iter().enumerate() {
        let n = series.0.len();
        let pts: Vec<Pos2> = series
            .0
            .iter()
            .enumerate()
            .map(|(j, v)| {
                let x = rect.right() - (n - 1 - j) as f32 * step;
                let y = rect.bottom() - (v / top).clamp(0.0, 1.0) * (rect.height() - 1.0);
                Pos2::new(x, y)
            })
            .collect();
        if pts.len() < 2 {
            continue;
        }
        if i == 0 {
            for w in pts.windows(2) {
                let quad = vec![
                    w[0],
                    w[1],
                    Pos2::new(w[1].x, rect.bottom()),
                    Pos2::new(w[0].x, rect.bottom()),
                ];
                p.add(egui::Shape::convex_polygon(quad, FILL, Stroke::NONE));
            }
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.5, *color)));
    }
}

/// A vertical bar gauge filled to `frac` (0–1), with `label` under it.
pub fn gauge(ui: &mut egui::Ui, size: Vec2, frac: f32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, BG);
    let text_h = 18.0;
    let bar = Rect::from_min_max(
        rect.min + Vec2::new(rect.width() * 0.3, 6.0),
        Pos2::new(rect.right() - rect.width() * 0.3, rect.bottom() - text_h),
    );
    let seg = 3.0;
    let lit_from = bar.bottom() - bar.height() * frac.clamp(0.0, 1.0);
    let mut y = bar.bottom();
    while y - seg >= bar.top() {
        let color = if y - seg >= lit_from - 0.5 { LINE } else { DIM };
        let half = (bar.width() - 2.0) / 2.0;
        for left in [bar.left(), bar.left() + half + 2.0] {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(left, y - seg + 1.0), Vec2::new(half, seg - 1.0)),
                0.0,
                color,
            );
        }
        y -= seg;
    }
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - text_h / 2.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        LINE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_keeps_the_last_samples() {
        let mut s = Series::default();
        for i in 0..(SAMPLES + 5) {
            s.push(i as f32);
        }
        assert_eq!(s.0.len(), SAMPLES);
        assert_eq!(s.0[0], 5.0);
        assert_eq!(s.max(), (SAMPLES + 4) as f32);
    }
}
