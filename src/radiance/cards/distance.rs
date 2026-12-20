//! Exact Euclidean distance transform on the integer lattice. Each axis
//! replaces a line f with g(x) = min_q(f(q) + (x−q)²). A lower envelope
//! of parabolas keeps the three passes linear in volume.
const EMPTY: u32 = u32::MAX;

pub(super) fn transform(ids: &[u32], [nx, ny, nz]: [usize; 3]) -> Vec<u32> {
    let mut result: Vec<_> = ids
        .iter()
        .map(|&id| if id == 0 { EMPTY } else { 0 })
        .collect();
    for (length, stride) in [(nx, 1), (nz, nx), (ny, nx * nz)] {
        for slab in result.chunks_exact_mut(length * stride) {
            for i in 0..stride {
                line(&mut slab[i..], length, stride);
            }
        }
    }
    result
}

fn line(values: &mut [u32], length: usize, stride: usize) {
    // At most one surviving parabola per coordinate. Squared distances
    // including the axis offset fit in 3·255² for a 256³ capture.
    let mut sites = [(0i32, 0i32, 0i32); 256];
    let mut count = 0;
    for q in 0..length as i32 {
        let f = values[q as usize * stride];
        if f == EMPTY {
            continue;
        }
        let base = f as i32 + q * q;
        let mut start = 0;
        while count > 0 {
            let (p, other, left) = sites[count - 1];
            // First integer x where this site is at least as good as p.
            start = -(other - base).div_euclid(2 * (q - p));
            if start > left {
                break;
            }
            count -= 1;
        }
        if count == 0 {
            start = 0;
        }
        if start < length as i32 {
            sites[count] = (q, base, start);
            count += 1;
        }
    }
    if count == 0 {
        return;
    }
    let mut i = 0;
    for x in 0..length as i32 {
        if i + 1 < count && sites[i + 1].2 <= x {
            i += 1;
        }
        let (p, base, _) = sites[i];
        values[x as usize * stride] = (base + x * (x - 2 * p)) as u32;
    }
}
