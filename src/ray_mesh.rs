//! Triangle acceleration structure shared by CPU queries and WebGPU.
//!
//! The flat format contains only numeric floats, including the integer
//! fields. A four-float header [nodes, retained, original, 0] precedes
//! eight-float preorder nodes and the retained 16-float triangle records.
//! A branch skips to its exclusive end on a miss. Leaf ranges index the
//! reordered records. Neither traversal needs a stack.
mod builder;
mod query;

pub use builder::build;
pub use query::trace;

const LIMIT: usize = 524_288;
const LEAF: usize = 6;
const ALLOCATION: &str = "Ray mesh allocation failed";
type Record = [f32; 16];
type Node = [f32; 8];
type Point = [f64; 3];

fn point(v: &[f32]) -> Point {
    [v[0] as f64, v[1] as f64, v[2] as f64]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

// An f32 pair's product fits exactly in f64. If a projected area is
// ambiguous, accumulate its six exact products as a short non-overlapping
// expansion. This also handles a tiny edge next to a very large vertex.
fn terms(a: Point, b: Point, c: Point, i: usize, j: usize) -> [f64; 6] {
    [
        a[i] * b[j],
        -a[j] * b[i],
        b[i] * c[j],
        -b[j] * c[i],
        c[i] * a[j],
        -c[j] * a[i],
    ]
}

fn grow(parts: &mut [f64], n: usize, mut q: f64) -> usize {
    let mut used = 0;
    for index in 0..n {
        let r = parts[index];
        let sum = q + r;
        let high = sum - q;
        let low = (q - (sum - high)) + (r - high);
        if low != 0. {
            parts[used] = low;
            used += 1;
        }
        q = sum;
    }
    parts[used] = q;
    used + 1
}

fn exact_area(a: Point, b: Point, c: Point, i: usize, j: usize) -> f64 {
    let mut parts = [0.; 6];
    let mut n = 0;
    for term in terms(a, b, c, i, j) {
        n = grow(&mut parts, n, term);
    }
    parts[..n].iter().sum()
}

fn normal(a: Point, b: Point, c: Point) -> Point {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let component = |i: usize, j: usize| {
        let pos = ab[i] * ac[j];
        let neg = ab[j] * ac[i];
        let value = pos - neg;
        if (pos == 0. && neg == 0.) || value.abs() > 8. * f64::EPSILON * (pos.abs() + neg.abs()) {
            value
        } else {
            exact_area(a, b, c, i, j)
        }
    };
    [component(1, 2), component(2, 0), component(0, 1)]
}

// Validate every field, including attributes on triangles that collapse.
fn valid(row: &Record) -> Result<bool, &'static str> {
    for v in row[..12].as_chunks::<4>().0 {
        if v[..3]
            .iter()
            .any(|x| !(-1_000_000.0..=1_000_000.0).contains(x))
        {
            return Err("Invalid ray mesh position");
        }
        if !(0.0..=16_777_215.0).contains(&v[3]) || v[3].trunc() != v[3] {
            return Err("Invalid ray mesh ID");
        }
    }
    if row[12..15].iter().any(|x| !(0.0..=1.0).contains(x)) || !(0.0..=65_504.0).contains(&row[15])
    {
        return Err("Invalid ray mesh colour or emission");
    }
    Ok(normal(point(row), point(&row[4..]), point(&row[8..])) != [0.; 3])
}

#[cfg(test)]
mod tests;
