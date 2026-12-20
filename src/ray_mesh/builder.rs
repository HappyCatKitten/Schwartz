use super::*;

const BINS: usize = 16;
// Adversarial clusters can isolate one item at a time. Switch to balanced
// splits for the tail so build recursion stays bounded even on Wasm.
const SAH_DEPTH: usize = 32;

#[derive(Clone, Copy)]
struct Bounds {
    lo: [f32; 3],
    hi: [f32; 3],
}

impl Bounds {
    const EMPTY: Self = Self {
        lo: [f32::INFINITY; 3],
        hi: [f32::NEG_INFINITY; 3],
    };
    fn include(&mut self, p: &[f32]) {
        for (i, &v) in p[..3].iter().enumerate() {
            self.lo[i] = self.lo[i].min(v);
            self.hi[i] = self.hi[i].max(v);
        }
    }
    fn extend(&mut self, b: &Self) {
        for i in 0..3 {
            self.lo[i] = self.lo[i].min(b.lo[i]);
            self.hi[i] = self.hi[i].max(b.hi[i]);
        }
    }
    fn cost(&self, n: usize) -> f64 {
        let [x, y, z] = sub(point(&self.hi), point(&self.lo));
        (x * y + y * z + z * x) * n as f64
    }
    fn node(&self, start: f32, end: usize) -> Node {
        // Guard both distant geometry and slabs passing through zero.
        let [x, y, z] = self.lo.map(|v| v.next_down().next_down() - 1.0e-6);
        let [u, v, w] = self.hi.map(|v| v.next_up().next_up() + 1.0e-6);
        [x, y, z, start, u, v, w, end as f32]
    }
}

struct Primitive {
    index: usize,
    bounds: Bounds,
    center: [f32; 3],
}

impl Primitive {
    fn new(index: usize, row: &Record) -> Self {
        let mut bounds = Bounds::EMPTY;
        bounds.include(row);
        bounds.include(&row[4..]);
        bounds.include(&row[8..]);
        let center = std::array::from_fn(|i| (row[i] + row[i + 4] + row[i + 8]) / 3.);
        Self {
            index,
            bounds,
            center,
        }
    }
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Bounds,
    count: usize,
}

#[derive(Clone, Copy)]
struct Axis {
    id: usize,
    lo: f64,
    scale: f64,
}

impl Axis {
    fn bin(&self, p: &Primitive) -> usize {
        let position = (p.center[self.id] as f64 - self.lo) * self.scale;
        (position as usize).min(BINS - 1)
    }
}

// Minimise the sum of child surface area times primitive count. The
// parent area and traversal cost are constant over the candidate splits.
fn choose(rows: &[Primitive], centers: Bounds) -> Option<(Axis, usize)> {
    let mut best = None;
    let mut score = (f64::INFINITY, usize::MAX);
    for id in 0..3 {
        let lo = centers.lo[id] as f64;
        let span = centers.hi[id] as f64 - lo;
        if span <= 0. {
            continue;
        }
        let axis = Axis {
            id,
            lo,
            scale: BINS as f64 / span,
        };
        let empty = Bin {
            bounds: Bounds::EMPTY,
            count: 0,
        };
        let mut bins = [empty; BINS];
        for p in rows {
            let item = &mut bins[axis.bin(p)];
            item.bounds.extend(&p.bounds);
            item.count += 1;
        }
        let mut right = [empty; BINS];
        let mut acc = empty;
        for i in (1..BINS).rev() {
            acc.count += bins[i].count;
            acc.bounds.extend(&bins[i].bounds);
            right[i] = acc;
        }
        let mut left = empty;
        for i in 1..BINS {
            left.count += bins[i - 1].count;
            left.bounds.extend(&bins[i - 1].bounds);
            let r = right[i];
            if left.count == 0 || r.count == 0 {
                continue;
            }
            let key = (
                left.bounds.cost(left.count) + r.bounds.cost(r.count),
                left.count.max(r.count),
            );
            if key < score {
                score = key;
                best = Some((axis, i));
            }
        }
    }
    best
}

fn split(rows: &mut [Primitive], centers: Bounds, depth: usize) -> usize {
    if depth < SAH_DEPTH {
        if let Some((axis, cut)) = choose(rows, centers) {
            let mut first = 0;
            for i in 0..rows.len() {
                if axis.bin(&rows[i]) < cut {
                    rows.swap(i, first);
                    first += 1;
                }
            }
            return first;
        }
        // Identical centroids. A median by array index is sufficient.
        return rows.len() / 2;
    }
    let extents = sub(point(&centers.hi), point(&centers.lo));
    let mut id = 0;
    for i in 1..3 {
        if extents[i] > extents[id] {
            id = i;
        }
    }
    let middle = rows.len() / 2;
    rows.select_nth_unstable_by(middle, |a, b| {
        a.center[id]
            .total_cmp(&b.center[id])
            .then(a.index.cmp(&b.index))
    });
    middle
}

fn emit(
    nodes: &mut Vec<Node>,
    rows: &mut [Primitive],
    first: usize,
    depth: usize,
) -> Result<(), &'static str> {
    let mut bounds = Bounds::EMPTY;
    let mut centers = Bounds::EMPTY;
    for p in rows.iter() {
        bounds.extend(&p.bounds);
        centers.include(&p.center);
    }
    nodes.try_reserve(1).map_err(|_| ALLOCATION)?;
    if rows.len() <= LEAF {
        nodes.push(bounds.node(first as f32, first + rows.len()));
    } else {
        let at = nodes.len();
        nodes.push([0.; 8]);
        let middle = split(rows, centers, depth);
        let (left, right) = rows.split_at_mut(middle);
        emit(nodes, left, first, depth + 1)?;
        emit(nodes, right, first + middle, depth + 1)?;
        nodes[at] = bounds.node(-1., nodes.len());
    }
    Ok(())
}

/// Build a preorder stackless BVH from a list of independent triangles.
///
/// Each record contains (A.xyz, owner, B.xyz, face, C.xyz, material,
/// linear RGB, emission). Invalid records reject the entire batch.
/// Collinear triangles are omitted. Retained records are copied verbatim,
/// including their original winding. Empty input yields a four-float header.
pub fn build(records: &[f32]) -> Result<Vec<f32>, &'static str> {
    let (source, tail) = records.as_chunks::<16>();
    if !tail.is_empty() || source.len() > LIMIT {
        return Err("Invalid ray mesh record count");
    }
    let mut rows = Vec::new();
    rows.try_reserve_exact(source.len())
        .map_err(|_| ALLOCATION)?;
    for (index, row) in source.iter().enumerate() {
        if valid(row)? {
            rows.push(Primitive::new(index, row));
        }
    }
    let mut nodes = Vec::new();
    if !rows.is_empty() {
        nodes
            .try_reserve_exact(rows.len() / 2 + 1)
            .map_err(|_| ALLOCATION)?;
        emit(&mut nodes, &mut rows, 0, 0)?;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(4 + 8 * nodes.len() + 16 * rows.len())
        .map_err(|_| ALLOCATION)?;
    out.extend_from_slice(&[
        nodes.len() as f32,
        rows.len() as f32,
        source.len() as f32,
        0.,
    ]);
    out.extend_from_slice(nodes.as_flattened());
    for p in rows {
        out.extend_from_slice(&source[p.index]);
    }
    Ok(out)
}
