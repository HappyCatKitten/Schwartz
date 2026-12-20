//! Extract a few proposals for importance sampling from the surface cache. A rectangle
//! is only a way to choose a direction. The trace still resolves visibility,
//! area coverage and the current outgoing radiance of whatever it hits.
use super::{Input, CARDS_PER_ROW};
use crate::{gpu, math::V3};

const LIMIT: usize = 8;
const WIDTH: usize = CARDS_PER_ROW as usize;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Guide {
    center: [f32; 4], // world position and integrated brightness
    shape: [f32; 4],  // half-width, half-height, dominant axis, inverse area
}
const _: () = assert!(std::mem::size_of::<Guide>() == 32);

#[cfg(feature = "layered_cards")]
fn guide_face(normal: &[u8], card: usize, axis: usize) -> bool {
    // Octahedral folding preserves the X and Y signs. Z is negative
    // outside the diamond. Use the strongest projected quadrant.
    let first = 2 * (card % WIDTH) + 4 * WIDTH * (card / WIDTH);
    let at = [0, 1, 2 * WIDTH, 2 * WIDTH + 1]
        .map(|q| 4 * (first + q))
        .into_iter()
        .max_by_key(|&p| normal[p + 2])
        .unwrap();
    let x = normal[at] as i32 * 2 - 255;
    let y = normal[at + 1] as i32 * 2 - 255;
    [x, y, 255 - x.abs() - y.abs()][axis] >= 0
}

/// Connected components use four-neighbour adjacency in the card plane.
/// Sort only the (at most eight) retained candidates. Disconnected panels
/// never form a giant empty rectangle extending across a whole building.
fn proposals(input: &Input<'_>) -> [Guide; LIMIT] {
    let count = input.stats.cards as usize;
    let [field, index, base, normal, emission] = input.planes.each_ref();
    let cells = input.stats.cells.map(|n| n as usize);
    let pitch = input.stats.pitch;
    let mut result = [Guide::default(); LIMIT];
    let mut support = [0.; LIMIT];
    let mut total_energy = 0.;
    let mut pending = Vec::new();
    let mut visited = vec![false; count];
    let mut power = [0.; 256];
    for (code, v) in power.iter_mut().enumerate() {
        *v = ((code as f32 * (8. / 255.)).exp2() - 1.).min(4.);
    }
    for start in 0..count {
        if visited[start] {
            continue;
        }
        let axis = index.data[4 * start + 3] as usize & 3;
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut lo = [usize::MAX; 2];
        let mut hi = [0; 2];
        let mut flux = 0.;
        let mut coverage = 0.;
        let mut depth = 0.;
        pending.push(start);
        visited[start] = true;
        while let Some(i) = pending.pop() {
            let cell = [0, 1, 2].map(|j| index.data[4 * i + j] as usize);
            #[cfg(feature = "layered_cards")]
            let paired_cell = {
                let at = cell[0] + cells[0] * (cell[2] + cells[2] * cell[1]);
                field.data[4 * at + 2] & 128 != 0
            };
            let mut active = false;
            let first = 2 * (i % WIDTH) + 4 * WIDTH * (i / WIDTH);
            for j in 0..4 {
                let x = j & 1;
                let y = j >> 1;
                let p = 4 * (first + x + 2 * WIDTH * y);
                let rgb = &emission.data[p..p + 3];
                let key = rgb[0].max(rgb[1]).max(rgb[2]);
                let d = base.data[p + 3];
                let area = normal.data[p + 2];
                if d == 0 || area == 0 {
                    continue;
                }
                let alpha = emission.data[p + 3];
                let peak = if (1..=250).contains(&alpha) {
                    crate::radiance::card_energy::peak(rgb, alpha).min(4.)
                } else {
                    power[key as usize]
                };
                if peak == 0. {
                    continue;
                }
                let score = peak * (area as f32 / 255.);
                flux += score;
                coverage += area as f32 / 255.;
                depth += score * (cell[axis] as f32 + (d - 1) as f32 / 254.);
                for (k, a) in [cell[u] * 2 + x, cell[v] * 2 + y].into_iter().enumerate() {
                    lo[k] = lo[k].min(a);
                    hi[k] = hi[k].max(a + 1);
                }
                active = true;
            }
            if !active {
                continue;
            }
            for k in [u, v] {
                for step in [-1, 1] {
                    let mut q = cell;
                    let Some(next) = q[k].checked_add_signed(step).filter(|x| *x < cells[k]) else {
                        continue;
                    };
                    q[k] = next;
                    let at = 4 * (q[0] + cells[0] * (q[2] + cells[2] * q[1]));
                    let r = &field.data[at..at + 4];
                    let paired = r[2] & 128 != 0;
                    if !paired && r[3] != 0 {
                        continue;
                    }
                    // The capture validator already checked all addresses.
                    let id =
                        (r[0] as usize + 256 * r[1] as usize + 65536 * (r[2] & 15) as usize) - 1;
                    let mut visit = |id: usize| {
                        if visited[id] || index.data[4 * id + 3] as usize & 3 != axis {
                            return;
                        }
                        #[cfg(feature = "layered_cards")]
                        if (paired || paired_cell)
                            && guide_face(normal.data, id, axis) != guide_face(normal.data, i, axis)
                        {
                            return;
                        }
                        visited[id] = true;
                        pending.push(id);
                    };
                    visit(id);
                    #[cfg(feature = "layered_cards")]
                    if paired {
                        let rank = super::secondary_rank(r, index.data[4 * id + 3]);
                        visit(count - 1 - rank);
                    }
                }
            }
        }
        let energy = flux * (0.25 * pitch * pitch);
        total_energy += energy;
        if energy <= result[LIMIT - 1].center[3] {
            continue;
        }
        let mut point = [0.; 3];
        point[axis] = depth / flux;
        point[u] = (lo[0] + hi[0]) as f32 * 0.25;
        point[v] = (lo[1] + hi[1]) as f32 * 0.25;
        let center = V3::from(&input.uniforms.origin) + V3::from(&point) * pitch;
        // The card trace accepts a plane up to 0.048 cells past the cell
        // crossing. Include that fringe (and a small roundoff allowance) in
        // the proposal so the tiny set of grazing hits cannot dominate a ray.
        let half = [0, 1].map(|j| ((hi[j] - lo[j]) as f32 * 0.25 + 0.052) * pitch);
        let guide = Guide {
            center: center.with(energy),
            shape: [half[0], half[1], axis as f32, 1. / (4. * half[0] * half[1])],
        };
        let mut i = LIMIT - 1;
        while i > 0 && result[i - 1].center[3] < energy {
            result[i] = result[i - 1];
            support[i] = support[i - 1];
            i -= 1;
        }
        result[i] = guide;
        let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
        support[i] = energy * (coverage / area as f32);
    }
    // A city with hundreds of small sign fragments is a poor match for
    // eight rectangles. Gate once per capture, before any camera movement.
    // Count only the fraction of each rectangle actually occupied by light.
    if support.iter().sum::<f32>() < 0.60 * total_energy {
        result.fill(Guide::default());
    }
    result
}

pub(super) fn upload(input: &Input<'_>) {
    let table = proposals(input);
    // Each entry is exactly two contiguous vec4s. The host copies them here.
    unsafe {
        gpu::card_guides(table.as_ptr().cast(), std::mem::size_of_val(&table));
    }
}

#[cfg(test)]
mod tests;
