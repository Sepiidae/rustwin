//! A squarified treemap: every file is a rectangle whose area is its share
//! of the folder, drawn as a shaded "cushion" so nesting stays visible.

use crate::scan::{Metric, Node};
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2};

pub struct Tile {
    pub rect: Rect,
    /// A drawn rectangle (file, or folder too small to split), not a container.
    pub leaf: bool,
    pub color: Color32,
    start: u32,
    len: u16,
}

/// Rectangles for one folder's tree; paths are child indices from the
/// scanned root.
#[derive(Default)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    paths: Vec<u32>,
}

impl Layout {
    pub fn path(&self, t: &Tile) -> &[u32] {
        &self.paths[t.start as usize..t.start as usize + t.len as usize]
    }

    /// The drawn rectangle under `p`.
    pub fn hit(&self, p: Pos2) -> Option<&Tile> {
        self.tiles
            .iter()
            .rev()
            .find(|t| t.leaf && t.rect.contains(p))
    }

    /// Where the item at `path` is, if it's big enough to have a place.
    pub fn find(&self, path: &[u32]) -> Option<Rect> {
        self.tiles
            .iter()
            .find(|t| self.path(t) == path)
            .map(|t| t.rect)
    }
}

/// Lays out `node` (found at `base`) in `rect`. `color` picks each drawn
/// rectangle's colour.
pub fn build(
    node: &Node,
    base: &[u32],
    rect: Rect,
    metric: Metric,
    color: &dyn Fn(&Node) -> Color32,
) -> Layout {
    let mut l = Layout::default();
    let mut path = base.to_vec();
    place(&mut l, node, &mut path, rect, metric, color, 0);
    l
}

fn place(
    l: &mut Layout,
    node: &Node,
    path: &mut Vec<u32>,
    rect: Rect,
    metric: Metric,
    color: &dyn Fn(&Node) -> Color32,
    depth: u32,
) {
    let mut kids: Vec<(u32, f64)> = node
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.deleted)
        .map(|(i, c)| (i as u32, metric.of(c) as f64))
        .filter(|(_, v)| *v > 0.0)
        .collect();
    let split = !kids.is_empty() && rect.width() >= 2.0 && rect.height() >= 2.0 && depth < 256;
    l.tiles.push(Tile {
        rect,
        leaf: !split,
        color: if split {
            Color32::TRANSPARENT
        } else {
            color(node)
        },
        start: l.paths.len() as u32,
        len: path.len().min(u16::MAX as usize) as u16,
    });
    l.paths.extend_from_slice(path);
    if !split {
        return;
    }
    kids.sort_by(|a, b| b.1.total_cmp(&a.1));
    let values: Vec<f64> = kids.iter().map(|k| k.1).collect();
    for ((i, _), r) in kids.iter().zip(squarify(&values, rect)) {
        // Sorted biggest first: once one is too small to see, so is the rest.
        if r.width() * r.height() < 0.5 {
            break;
        }
        path.push(*i);
        place(
            l,
            &node.children[*i as usize],
            path,
            r,
            metric,
            color,
            depth + 1,
        );
        path.pop();
    }
}

/// Splits `rect` into rectangles with areas proportional to `values`
/// (biggest first), keeping them as close to square as possible
/// (Bruls, Huizing and van Wijk).
pub fn squarify(values: &[f64], rect: Rect) -> Vec<Rect> {
    let total: f64 = values.iter().sum();
    let mut out = Vec::with_capacity(values.len());
    if total <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return out;
    }
    let scale = (rect.width() as f64 * rect.height() as f64) / total;
    let v: Vec<f64> = values.iter().map(|x| x * scale).collect();
    let (mut x0, mut y0) = (rect.left() as f64, rect.top() as f64);
    let (x1, y1) = (rect.right() as f64, rect.bottom() as f64);
    let worst = |max: f64, min: f64, sum: f64, side: f64| {
        let s2 = side * side;
        let q = sum * sum;
        (s2 * max / q).max(q / (s2 * min))
    };
    let mut i = 0;
    while i < v.len() {
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0.0 || h <= 0.0 {
            break;
        }
        let side = w.min(h);
        let mut j = i + 1;
        let mut sum = v[i];
        let mut best = worst(v[i], v[i], sum, side);
        while j < v.len() {
            let s = sum + v[j];
            let r = worst(v[i], v[j], s, side);
            if r > best {
                break;
            }
            best = r;
            sum = s;
            j += 1;
        }
        // The row runs along the short side; its thickness fits its total.
        let thick = sum / side;
        if w >= h {
            let mut y = y0;
            for &a in &v[i..j] {
                let hh = a / thick;
                out.push(rect_f(x0, y, x0 + thick, y + hh));
                y += hh;
            }
            x0 += thick;
        } else {
            let mut x = x0;
            for &a in &v[i..j] {
                let ww = a / thick;
                out.push(rect_f(x, y0, x + ww, y0 + thick));
                x += ww;
            }
            y0 += thick;
        }
        i = j;
    }
    out
}

fn rect_f(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect::from_min_max(pos2(x0 as f32, y0 as f32), pos2(x1 as f32, y1 as f32))
}

/// Draws the tiles; `dim(tile)` greys out ones that aren't highlighted.
pub fn paint(painter: &Painter, l: &Layout, dim: &dyn Fn(&Tile) -> bool) {
    let mut mesh = Mesh::default();
    for t in l.tiles.iter().filter(|t| t.leaf) {
        let c = if dim(t) {
            mix(t.color, Color32::from_gray(200), 0.8)
        } else {
            t.color
        };
        cushion(&mut mesh, t.rect, c);
        if mesh.vertices.len() > 60_000 {
            painter.add(Shape::mesh(std::mem::take(&mut mesh)));
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Outlines the item at `path`.
pub fn highlight(painter: &Painter, l: &Layout, path: &[u32], strong: bool) {
    if let Some(r) = l.find(path) {
        let r = r.shrink(0.5);
        if strong {
            painter.rect_stroke(r, 0.0, Stroke::new(3.0, Color32::WHITE), StrokeKind::Inside);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
        } else {
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.5, Color32::from_white_alpha(220)),
                StrokeKind::Inside,
            );
        }
    }
}

/// A rectangle that's light in the middle and dark at the corners.
fn cushion(mesh: &mut Mesh, r: Rect, c: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(r.center(), mix(c, Color32::WHITE, 0.45));
    let dark = mix(c, Color32::BLACK, 0.45);
    for p in [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ] {
        mesh.colored_vertex(p, dark);
    }
    for k in 1..=4 {
        mesh.add_triangle(i, i + k, i + k % 4 + 1);
    }
}

/// `a` moved toward `b` by `t` (0–1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Kind;

    #[test]
    fn squarify_fills_the_rect_in_proportion() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(600.0, 400.0));
        let v = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let out = squarify(&v, r);
        assert_eq!(out.len(), v.len());
        let total: f64 = v.iter().sum();
        let mut area = 0.0;
        for (rect, val) in out.iter().zip(v) {
            let a = (rect.width() * rect.height()) as f64;
            assert!((a - val / total * 240_000.0).abs() < 1.0, "{rect:?}");
            assert!(r.expand(0.01).contains_rect(*rect), "{rect:?}");
            area += a;
        }
        assert!((area - 240_000.0).abs() < 1.0);
        // Squarified: nothing absurdly thin.
        let worst = out
            .iter()
            .map(|r| r.width().max(r.height()) / r.width().min(r.height()))
            .fold(0.0f32, f32::max);
        assert!(worst < 3.0, "aspect {worst}");
    }

    #[test]
    fn layout_paths_point_back_into_the_tree() {
        let mut root = Node::new("r", Kind::Dir, 0, 0);
        let mut sub = Node::new("sub", Kind::Dir, 0, 0);
        sub.push(Node::new("big.mov", Kind::File, 800, 0));
        sub.push(Node::new("small.txt", Kind::File, 100, 0));
        root.push(Node::new("a.zip", Kind::File, 100, 0));
        root.push(sub);
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        let l = build(&root, &[], r, Metric::Size, &|_| Color32::RED);
        let leaves: Vec<&[u32]> = l
            .tiles
            .iter()
            .filter(|t| t.leaf)
            .map(|t| l.path(t))
            .collect();
        assert_eq!(leaves, vec![&[1u32, 0][..], &[1, 1], &[0]]);
        let hit = l.hit(pos2(10.0, 10.0)).unwrap();
        assert_eq!(root.get(l.path(hit)).unwrap().name.as_ref(), "big.mov");
        assert!(l.find(&[1]).unwrap().width() > 80.0);
    }
}
