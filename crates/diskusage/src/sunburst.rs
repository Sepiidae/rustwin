//! A sunburst: the folder is the disc in the middle and each ring outward is
//! one level deeper, every item an arc as wide as its share.

use crate::scan::{Metric, Node};
use crate::treemap::mix;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, epaint::PathShape, pos2};
use std::f32::consts::TAU;

pub const RINGS: usize = 6;

/// One colour per item in the first ring; deeper rings get lighter shades.
pub const PALETTE: [Color32; 10] = [
    Color32::from_rgb(130, 40, 40),
    Color32::from_rgb(40, 120, 40),
    Color32::from_rgb(70, 70, 140),
    Color32::from_rgb(200, 90, 70),
    Color32::from_rgb(140, 70, 150),
    Color32::from_rgb(110, 130, 40),
    Color32::from_rgb(40, 120, 140),
    Color32::from_rgb(210, 180, 40),
    Color32::from_rgb(150, 100, 60),
    Color32::from_rgb(90, 90, 110),
];

pub struct Seg {
    pub r0: f32,
    pub r1: f32,
    /// Angles clockwise from the top, in radians.
    pub a0: f32,
    pub a1: f32,
    pub color: Color32,
    start: u32,
    len: u16,
}

#[derive(Default)]
pub struct Layout {
    pub center: Pos2,
    pub hole: f32,
    pub radius: f32,
    pub segs: Vec<Seg>,
    paths: Vec<u32>,
}

pub enum Hit<'a> {
    Center,
    Seg(&'a Seg),
}

impl Layout {
    pub fn path(&self, s: &Seg) -> &[u32] {
        &self.paths[s.start as usize..s.start as usize + s.len as usize]
    }

    pub fn hit(&self, p: Pos2) -> Option<Hit<'_>> {
        let d = p - self.center;
        let r = d.length();
        if r < self.hole {
            return Some(Hit::Center);
        }
        if r > self.radius {
            return None;
        }
        let a = d.x.atan2(-d.y).rem_euclid(TAU);
        self.segs
            .iter()
            .find(|s| r >= s.r0 && r < s.r1 && a >= s.a0 && a < s.a1)
            .map(Hit::Seg)
    }

    pub fn find(&self, path: &[u32]) -> Option<&Seg> {
        self.segs.iter().find(|s| self.path(s) == path)
    }
}

pub fn build(node: &Node, base: &[u32], rect: Rect, metric: Metric) -> Layout {
    let radius = (rect.width().min(rect.height()) / 2.0 - 6.0).max(10.0);
    let hole = radius * 0.3;
    let mut l = Layout {
        center: rect.center(),
        hole,
        radius,
        ..Default::default()
    };
    let ring = (radius - hole) / RINGS as f32;
    let mut path = base.to_vec();
    place(&mut l, node, &mut path, 1, 0.0, TAU, None, ring, metric);
    l
}

#[allow(clippy::too_many_arguments)]
fn place(
    l: &mut Layout,
    node: &Node,
    path: &mut Vec<u32>,
    depth: usize,
    a0: f32,
    a1: f32,
    color: Option<Color32>,
    ring: f32,
    metric: Metric,
) {
    let mut kids: Vec<(u32, u64)> = node
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.deleted)
        .map(|(i, c)| (i as u32, metric.of(c)))
        .filter(|(_, v)| *v > 0)
        .collect();
    let total: u64 = kids.iter().map(|k| k.1).sum();
    if total == 0 {
        return;
    }
    kids.sort_by_key(|k| std::cmp::Reverse(k.1));
    let r0 = l.hole + ring * (depth - 1) as f32;
    let mut a = a0;
    for (n, (i, v)) in kids.into_iter().enumerate() {
        let span = (a1 - a0) * (v as f64 / total as f64) as f32;
        // Too thin to see or point at: so are the rest, which are smaller.
        if span * (r0 + ring) < 1.0 {
            break;
        }
        let c = match color {
            None => PALETTE[n % PALETTE.len()],
            Some(parent) => mix(parent, Color32::WHITE, 0.16 + 0.05 * (n % 3) as f32),
        };
        path.push(i);
        l.segs.push(Seg {
            r0,
            r1: r0 + ring,
            a0: a,
            a1: a + span,
            color: c,
            start: l.paths.len() as u32,
            len: path.len().min(u16::MAX as usize) as u16,
        });
        l.paths.extend_from_slice(path);
        let child = &node.children[i as usize];
        if depth < RINGS && child.is_dir() {
            place(
                l,
                child,
                path,
                depth + 1,
                a,
                a + span,
                Some(c),
                ring,
                metric,
            );
        }
        path.pop();
        a += span;
    }
}

fn point(c: Pos2, r: f32, a: f32) -> Pos2 {
    pos2(c.x + r * a.sin(), c.y - r * a.cos())
}

fn outline(c: Pos2, s: &Seg) -> Vec<Pos2> {
    let steps = (((s.a1 - s.a0) / 0.04).ceil() as usize).max(1);
    let at = |k: usize| s.a0 + (s.a1 - s.a0) * k as f32 / steps as f32;
    let mut pts: Vec<Pos2> = (0..=steps).map(|k| point(c, s.r1, at(k))).collect();
    pts.extend((0..=steps).rev().map(|k| point(c, s.r0, at(k))));
    pts
}

pub fn paint(painter: &Painter, l: &Layout, dim: &dyn Fn(&Seg) -> bool) {
    let mut mesh = Mesh::default();
    for s in &l.segs {
        let color = if dim(s) {
            mix(s.color, Color32::from_gray(225), 0.8)
        } else {
            s.color
        };
        let steps = (((s.a1 - s.a0) / 0.04).ceil() as u32).max(1);
        let base = mesh.vertices.len() as u32;
        for k in 0..=steps {
            let a = s.a0 + (s.a1 - s.a0) * k as f32 / steps as f32;
            mesh.colored_vertex(point(l.center, s.r0, a), color);
            mesh.colored_vertex(point(l.center, s.r1, a), color);
        }
        for k in 0..steps {
            let v = base + k * 2;
            mesh.add_triangle(v, v + 1, v + 2);
            mesh.add_triangle(v + 1, v + 3, v + 2);
        }
    }
    painter.add(Shape::mesh(mesh));
    // Thin white gaps between arcs, where there's room for them.
    for s in &l.segs {
        if (s.a1 - s.a0) * s.r1 > 3.0 {
            painter.add(PathShape::closed_line(
                outline(l.center, s),
                Stroke::new(1.0, Color32::WHITE),
            ));
        }
    }
}

/// Outlines the arc at `path`.
pub fn highlight(painter: &Painter, l: &Layout, path: &[u32], strong: bool) {
    if let Some(s) = l.find(path) {
        let stroke = if strong {
            Stroke::new(2.5, Color32::BLACK)
        } else {
            Stroke::new(2.0, Color32::from_black_alpha(120))
        };
        painter.add(PathShape::closed_line(outline(l.center, s), stroke));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Kind;
    use eframe::egui::vec2;

    #[test]
    fn arcs_share_the_circle_and_hit_back() {
        let mut root = Node::new("r", Kind::Dir, 0, 0);
        let mut sub = Node::new("sub", Kind::Dir, 0, 0);
        sub.push(Node::new("x", Kind::File, 300, 0));
        root.push(sub);
        root.push(Node::new("y", Kind::File, 100, 0));
        let rect = Rect::from_center_size(pos2(100.0, 100.0), vec2(200.0, 200.0));
        let l = build(&root, &[7], rect, Metric::Size);
        let first: Vec<&Seg> = l.segs.iter().filter(|s| s.r0 == l.hole).collect();
        assert_eq!(first.len(), 2);
        assert!((first[0].a1 - TAU * 0.75).abs() < 1e-4);
        assert!((first[1].a1 - TAU).abs() < 1e-4);
        // Just right of the top, in the first ring: "sub".
        let p = pos2(105.0, 100.0 - l.hole - 2.0);
        match l.hit(p) {
            Some(Hit::Seg(s)) => assert_eq!(l.path(s), &[7, 0]),
            _ => panic!("no hit"),
        }
        assert!(matches!(l.hit(rect.center()), Some(Hit::Center)));
        assert!(l.find(&[7, 0, 0]).is_some(), "second ring");
    }
}
