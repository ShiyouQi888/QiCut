//! Resolve bounded SVG path lengths for native stroke animation.
use super::QiCutOpenFilmNode;
use tiny_skia_path::PathSegment;

type Point = (f64, f64);

/// A bounded polyline in SVG user coordinates, with cumulative arc lengths.
pub(super) struct QiCutSvgPath {
    segments: Vec<(Point, Point, f64, f64)>,
    pub(super) length: f64,
}

impl QiCutSvgPath {
    fn line(&mut self, a: Point, b: Point) -> Option<()> {
        let length = distance(a, b);
        if !length.is_finite() || self.segments.len() >= 65_536 {
            return None;
        }
        if length > 0.0 {
            let start = self.length;
            self.length += length;
            self.segments.push((a, b, start, self.length));
        }
        (self.length <= 1_000_000.0).then_some(())
    }

    fn cubic(&mut self, a: Point, b: Point, c: Point, d: Point, depth: u32) -> Option<()> {
        let chord = distance(a, d);
        let polygon = distance(a, b) + distance(b, c) + distance(c, d);
        if !polygon.is_finite() {
            return None;
        }
        if depth >= 12 || polygon - chord < 0.0001 {
            return self.line(a, d);
        }
        let (ab, bc, cd) = (midpoint(a, b), midpoint(b, c), midpoint(c, d));
        let (abc, bcd) = (midpoint(ab, bc), midpoint(bc, cd));
        let mid = midpoint(abc, bcd);
        self.cubic(a, ab, abc, mid, depth + 1)?;
        self.cubic(mid, bcd, cd, d, depth + 1)
    }

    pub(super) fn point_at(&self, distance: f64) -> Option<Point> {
        if !distance.is_finite() {
            return None;
        }
        let distance = distance.clamp(0.0, self.length);
        let index = self
            .segments
            .partition_point(|segment| segment.3 < distance);
        let &(a, b, start, end) = self
            .segments
            .get(index.min(self.segments.len().checked_sub(1)?))?;
        let t = (distance - start) / (end - start);
        Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn midpoint(a: Point, b: Point) -> Point {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

pub(super) fn qicut_path_length(nodes: &[QiCutOpenFilmNode], id: &str) -> Option<f64> {
    Some(qicut_path_geometry(nodes, id)?.length)
}

pub(super) fn qicut_path_geometry(nodes: &[QiCutOpenFilmNode], id: &str) -> Option<QiCutSvgPath> {
    let mut found = nodes
        .iter()
        .filter(|n| n.element.attrs.get("id").is_some_and(|v| v == id));
    let node = found.next()?;
    if found.next().is_some() || node.element.tag != "path" {
        return None;
    }
    let data = node.element.attrs.get("d")?;
    if data.len() > 65_536 || data.contains(['\'', '"', '<', '>', '&']) {
        return None;
    }
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'><path fill='none' stroke='black' d=\"{data}\"/></svg>"
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let usvg::Node::Path(path) = tree.root().children().first()? else {
        return None;
    };
    let mut geometry = QiCutSvgPath {
        segments: Vec::new(),
        length: 0.0,
    };
    let (mut current, mut start) = ((0.0, 0.0), (0.0, 0.0));
    for (index, segment) in path.data().segments().enumerate() {
        if index >= 65_536 {
            return None;
        }
        match segment {
            PathSegment::MoveTo(p) => {
                current = (f64::from(p.x), f64::from(p.y));
                start = current;
            }
            PathSegment::LineTo(p) => {
                let end = (f64::from(p.x), f64::from(p.y));
                geometry.line(current, end)?;
                current = end;
            }
            PathSegment::QuadTo(p, q) => {
                let control = (f64::from(p.x), f64::from(p.y));
                let end = (f64::from(q.x), f64::from(q.y));
                let b = (
                    current.0 + (control.0 - current.0) * 2.0 / 3.0,
                    current.1 + (control.1 - current.1) * 2.0 / 3.0,
                );
                let c = (
                    end.0 + (control.0 - end.0) * 2.0 / 3.0,
                    end.1 + (control.1 - end.1) * 2.0 / 3.0,
                );
                geometry.cubic(current, b, c, end, 0)?;
                current = end;
            }
            PathSegment::CubicTo(p, q, r) => {
                let end = (f64::from(r.x), f64::from(r.y));
                geometry.cubic(
                    current,
                    (f64::from(p.x), f64::from(p.y)),
                    (f64::from(q.x), f64::from(q.y)),
                    end,
                    0,
                )?;
                current = end;
            }
            PathSegment::Close => {
                geometry.line(current, start)?;
                current = start;
            }
        }
    }
    (geometry.length > 0.0).then_some(geometry)
}
