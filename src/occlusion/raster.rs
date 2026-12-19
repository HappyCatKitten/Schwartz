//! Eight corners, one convex hull, at most one covered span per row.
//! All scratch storage is fixed-size and lives on the stack.
use super::{
    project::{Point, Solid},
    Level, EMPTY,
};

fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

// Monotone chain. Collinear vertices and coincident projected corners need
// no separate edge. The final point repeats the first to close the polygon.
fn convex_hull(points: &mut [Point; 8], chain: &mut [Point; 16]) -> usize {
    points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut n = 0;
    for &p in points.iter() {
        while n >= 2 && turn(chain[n - 2], chain[n - 1], p) <= 0. {
            n -= 1;
        }
        chain[n] = p;
        n += 1;
    }
    let lower = n;
    for &p in points[..7].iter().rev() {
        while n > lower && turn(chain[n - 2], chain[n - 1], p) <= 0. {
            n -= 1;
        }
        chain[n] = p;
        n += 1;
    }
    n - 1
}

#[derive(Clone, Copy, Default)]
struct Edge {
    a: f64,
    b: f64,
    c: f64,
}

pub(super) fn fill(mut s: Solid, base: Level, depths: &mut [f32]) -> Option<u32> {
    let mut hull = [Point::default(); 16];
    let n = convex_hull(&mut s.points, &mut hull);
    if !(3..=8).contains(&n) {
        return None;
    }
    let mut lines = [Edge::default(); 8];
    let [mx, my] = s.margin;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        let p = hull[i];
        let q = hull[i + 1];
        low = low.min(p.y);
        high = high.max(p.y);
        let (a, b) = (p.y - q.y, q.x - p.x);
        let norm = a.abs().max(b.abs());
        if norm < 1e-10 {
            return None;
        }
        let (a, b) = (a / norm, b / norm);
        // CCW edge test: a*x+b*y+c>0. Its minimum over a unit square
        // uses the far endpoint on each negative axis. Erode once more
        // for projection error, subpixel jitter and strict edge exclusion.
        let c = -(a * p.x + b * p.y) + a.min(0.) + b.min(0.) - a.abs() * mx - b.abs() * my - 1e-7;
        lines[i] = Edge { a, b, c };
    }
    let y0 = (low + my).ceil() as usize;
    let y1 = ((high - my).floor() as usize).min(base.height);
    let mut writes = false;
    let mut new_cells = 0;
    'rows: for y in y0..y1 {
        let mut left = -1f64;
        let mut right = base.width as f64;
        for e in &lines[..n] {
            let at = e.b * y as f64 + e.c;
            if e.a > 0. {
                left = left.max(-at / e.a);
            } else if e.a < 0. {
                right = right.min(-at / e.a);
            } else if at <= 0. {
                continue 'rows;
            }
        }
        let x0 = (left.floor() + 1.) as usize;
        let x1 = right.ceil() as usize;
        if x0 >= x1 {
            continue;
        }
        writes = true;
        let row = base.start + y * base.width;
        for depth in &mut depths[row + x0..row + x1] {
            new_cells += u32::from(*depth == EMPTY);
            *depth = depth.min(s.far);
        }
    }
    writes.then_some(new_cells)
}
