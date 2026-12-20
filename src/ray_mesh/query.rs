use super::*;

const CORRUPT: &str = "Malformed ray mesh";

fn index(v: f32, limit: usize) -> Result<usize, &'static str> {
    if v >= 0. && v <= limit as f32 && v.trunc() == v {
        Ok(v as usize)
    } else {
        Err(CORRUPT)
    }
}

// Check the entire supplied layout once per batch. For each branch the
// left child's escape names the right sibling. The right child's escape
// must match the parent's. These properties plus the root escape prove
// complete binary preorder coverage without a traversal stack.
fn after(nodes: &[Node], i: usize) -> Result<usize, &'static str> {
    let n = nodes.get(i).ok_or(CORRUPT)?;
    if n[3] != -1. {
        return Ok(i + 1);
    }
    let end = index(n[7], nodes.len())?;
    if end < i + 3 || (end - i).is_multiple_of(2) {
        return Err(CORRUPT);
    }
    Ok(end)
}

fn contains(node: &Node, p: &[f32]) -> bool {
    (0..3).all(|axis| node[axis] <= p[axis] && p[axis] <= node[axis + 4])
}

struct Mesh<'a> {
    nodes: &'a [Node],
    records: &'a [Record],
}

impl<'a> Mesh<'a> {
    fn checked(tree: &'a [f32]) -> Result<Self, &'static str> {
        let header = tree.get(..4).ok_or(CORRUPT)?;
        let original = index(header[2], LIMIT)?;
        let count = index(header[1], original)?;
        let size = index(header[0], (2 * count).saturating_sub(1))?;
        if header[3] != 0. || tree.len() != 4 + 8 * size + 16 * count {
            return Err(CORRUPT);
        }
        let (boxes, triangles) = tree[4..].split_at(8 * size);
        let nodes = boxes.as_chunks::<8>().0;
        let records = triangles.as_chunks::<16>().0;
        if size != 0 && after(nodes, 0)? != size {
            return Err(CORRUPT);
        }
        let mut next = 0;
        for (i, n) in nodes.iter().enumerate() {
            if (0..3).any(|axis| {
                !n[axis].is_finite() || !n[axis + 4].is_finite() || n[axis] > n[axis + 4]
            }) {
                return Err(CORRUPT);
            }
            if n[3] == -1. {
                let left = i + 1;
                let right = after(nodes, left)?;
                if after(nodes, right)? != after(nodes, i)? {
                    return Err(CORRUPT);
                }
                for child in [&nodes[left], &nodes[right]] {
                    if !contains(n, child) || !contains(n, &child[4..]) {
                        return Err(CORRUPT);
                    }
                }
            } else {
                let end = index(n[7], count)?;
                if n[3] != next as f32 || end <= next || end - next > LEAF {
                    return Err(CORRUPT);
                }
                for row in &records[next..end] {
                    if !valid(row)?
                        || !contains(n, row)
                        || !contains(n, &row[4..])
                        || !contains(n, &row[8..])
                    {
                        return Err(CORRUPT);
                    }
                }
                next = end;
            }
        }
        if next != count {
            return Err(CORRUPT);
        }
        Ok(Self { nodes, records })
    }
}

// Signed area of ABC dotted with (p-q-direction*t). Recover low
// products for nearly parallel rays and ambiguous interval endpoints.
// Every input pair product in terms() already fits exactly in f64.
#[cold]
fn exact_volume(a: Point, b: Point, c: Point, p: Point, q: Point, direction: Point, t: f64) -> f64 {
    let mut parts = [0.; 144]; // 3 components * 6 products * 4 factors * 2 halves
    let mut n = 0;
    for i in 0..3 {
        let travel = direction[i] * t;
        let residual = direction[i].mul_add(t, -travel);
        for xy in terms(a, b, c, (i + 1) % 3, (i + 2) % 3) {
            if xy == 0. {
                continue;
            }
            for z in [p[i], -q[i], -travel, -residual] {
                if z != 0. {
                    let product = xy * z;
                    let low = xy.mul_add(z, -product);
                    if low != 0. {
                        n = grow(&mut parts, n, low);
                    }
                    n = grow(&mut parts, n, product);
                }
            }
        }
    }
    parts[..n].iter().sum()
}

fn volume(a: Point, b: Point, c: Point, n: Point, p: Point, q: Point) -> f64 {
    let v = sub(p, q);
    let x = n[0] * v[0];
    let y = n[1] * v[1];
    let z = n[2] * v[2];
    let sum = x + y + z;
    let scale = x.abs() + y.abs() + z.abs();
    if scale == 0. || sum.abs() > 32. * f64::EPSILON * scale {
        sum
    } else {
        exact_volume(a, b, c, p, q, [0.; 3], 0.)
    }
}

struct Ray {
    origin: Point,
    direction: Point,
    inverse: Point,
    min: f64,
    max: f64,
}

impl Ray {
    fn new(raw: &[f32; 8]) -> Result<Self, &'static str> {
        let direction = point(&raw[4..]);
        if !raw.iter().all(|v| v.is_finite()) || raw[3] > raw[7] || direction == [0.; 3] {
            return Err("Invalid ray");
        }
        Ok(Self {
            origin: point(raw),
            direction,
            inverse: direction.map(|v| if v == 0. { 0. } else { 1. / v }),
            min: raw[3] as f64,
            max: raw[7] as f64,
        })
    }

    fn intersects(&self, node: &Node) -> bool {
        let mut lo = self.min;
        let mut hi = self.max;
        for i in 0..3 {
            let a = node[i] as f64 - self.origin[i];
            let b = node[i + 4] as f64 - self.origin[i];
            let inv = self.inverse[i];
            if inv == 0. {
                if a > 0. || b < 0. {
                    return false;
                }
            } else {
                let a = a * inv;
                let b = b * inv;
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if lo > hi {
                    return false;
                }
            }
        }
        true
    }

    // Test oriented edge volumes directly. There is no area threshold
    // and no barycentric tolerance that could close a real narrow gap.
    fn hit(&self, row: &Record) -> Option<(f64, f64, f64, Point)> {
        let a = point(row);
        let b = point(&row[4..]);
        let c = point(&row[8..]);
        let o = self.origin;
        let edge = |x: Point, y: Point| volume(o, x, y, normal(o, x, y), self.direction, [0.; 3]);
        let u = edge(b, c);
        let v = edge(c, a);
        if u.min(v) < 0. && u.max(v) > 0. {
            return None;
        }
        let w = edge(a, b);
        if u.min(v).min(w) < 0. && u.max(v).max(w) > 0. {
            return None;
        }
        let total = u + v + w;
        if total == 0. {
            return None;
        }
        let n = normal(a, b, c);
        let denominator = volume(a, b, c, n, self.direction, [0.; 3]);
        if denominator == 0. {
            return None;
        }
        let mut t = volume(a, b, c, n, a, o) / denominator;
        // A vertex hit can land a few f64 ulps either side of the
        // interval after the plane division. Re-evaluate the residual
        // at that endpoint instead of widening the accepted interval.
        for bound in [self.min, self.max] {
            if t != bound && t as f32 == bound as f32 {
                t = bound + exact_volume(a, b, c, a, o, self.direction, bound) / denominator;
            }
        }
        if t < self.min || t > self.max {
            return None;
        }
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        Some((t, v / total, w / total, n.map(|x| x / length)))
    }

    fn nearest(mut self, mesh: &Mesh<'_>) -> [f32; 12] {
        let mut out = [0.; 12];
        out[3] = -1.;
        let mut at = 0;
        while at < mesh.nodes.len() {
            let node = &mesh.nodes[at];
            at += 1;
            out[10] += 1.;
            if !self.intersects(node) {
                if node[3] == -1. {
                    at = node[7] as usize;
                }
                continue;
            }
            if node[3] == -1. {
                continue;
            }
            for index in node[3] as usize..node[7] as usize {
                out[11] += 1.;
                let row = &mesh.records[index];
                let Some((t, b, c, n)) = self.hit(row) else {
                    continue;
                };
                if out[3] >= 0. && t == self.max {
                    continue;
                }
                self.max = t;
                out[..10].copy_from_slice(&[
                    t as f32,
                    b as f32,
                    c as f32,
                    index as f32,
                    n[0] as f32,
                    n[1] as f32,
                    n[2] as f32,
                    row[3],
                    row[7],
                    row[11],
                ]);
            }
        }
        out
    }
}

/// Trace finite (origin.xyz, minT, direction.xyz, maxT) records. Both
/// endpoints are included. Direction need not have unit length. The
/// returned distance is the parameter t in origin + direction * t.
///
/// Each result is (t, baryB, baryC, ordered index, winding normal.xyz,
/// owner, face, material, node visits, triangle tests). The first ordered
/// triangle wins exact ties. A miss has index -1 and zero hit fields.
pub fn trace(tree: &[f32], rays: &[f32]) -> Result<Vec<f32>, &'static str> {
    let (batch, remainder) = rays.as_chunks::<8>();
    if !remainder.is_empty() {
        return Err("Invalid ray record count");
    }
    let mesh = Mesh::checked(tree)?;
    let mut out = Vec::new();
    out.try_reserve_exact(batch.len().checked_mul(12).ok_or(ALLOCATION)?)
        .map_err(|_| ALLOCATION)?;
    for raw in batch {
        out.extend_from_slice(&Ray::new(raw)?.nearest(&mesh));
    }
    Ok(out)
}
