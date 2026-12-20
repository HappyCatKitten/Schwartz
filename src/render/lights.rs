//! Conservative tiled light assignment for the main camera and the
//! planar reflection. A 16 × 8 grid needs one 32-bit mask per screen tile.
//! Tile boundaries pass through the eye and use the exact jittered clip
//! transform. Spheres crossing the camera plane need no special projection.
use super::*;

#[cfg(feature = "tiled_lights")]
pub(crate) mod grid;

fn partitions<const N: usize>(clip: M4, axis: usize) -> [Plane; N] {
    let a = clip.row(axis);
    let b = clip.row(3);
    std::array::from_fn(|i| {
        let t = i as f32 * 2. / (N as f32 - 1.) - 1.;
        let n = V3::from(&a) - V3::from(&b) * t;
        let s = n.len().max(1.0e-12).recip();
        Plane {
            n: n * s,
            d: (a[3] - b[3] * t) * s,
        }
    })
}

fn span(edges: &[Plane], p: V3, r: f32) -> std::ops::Range<usize> {
    let distance = |edge: &Plane| edge.n.dot(p) + edge.d;
    let n = edges.len() - 1;
    let mut lo = 0;
    while lo < n && distance(&edges[lo + 1]) > r {
        lo += 1;
    }
    let mut hi = n;
    while hi > lo && distance(&edges[hi - 1]) < -r {
        hi -= 1;
    }
    lo..hi
}

pub(super) fn bin(frame: &mut Frame) {
    let columns = partitions::<17>(frame.clip, 0);
    let rows = partitions::<9>(frame.clip, 1);
    let planes = Frustum::new(frame.clip);
    for (i, l) in frame.lights[..frame.options[2] as usize].iter().enumerate() {
        let mut p = V3::from(&l.pos_radius);
        let r = l.pos_radius[3] + 0.002;
        for view in 0..=usize::from(frame.lake[3] > 0.5) {
            if view == 1 {
                p.y = 2. * frame.lake[0] - p.y;
            }
            if !planes.visible(p, r) {
                continue;
            }
            let x = span(&columns, p, r);
            for y in span(&rows, p, r) {
                for tile in &mut frame.light_mask[view][y][x.clone()] {
                    *tile |= 1 << i;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_visible_surface_loses_an_in_range_light() {
        let mut random = crate::noise::Rng(1728);
        for case in 0..60 {
            let at = random.disc(180.) + Y * random.range(1., 90.);
            let camera = Camera::new(at, Y * 5., random.range(28., 100.));
            let ratio = random.range(0.38, 2.1);
            let mut f = Frame {
                clip: camera.matrices(ratio, [0.001, -0.0007]).0,
                ..Frame::default()
            };
            f.lake[0] = random.range(-4., 19.);
            f.lake[3] = 1.;
            f.options[2] = 32.;
            let mut samples = [ZERO; 32];
            for (i, p) in samples.iter_mut().enumerate() {
                let ray = camera.ray(random.range(-0.96, 0.96), random.range(-0.96, 0.96), ratio);
                *p = at + ray * random.range(0.15, 350.);
                let offset = random.disc(21.) + Y * random.range(-12., 12.);
                let mut light = *p + offset;
                if case % 2 != 0 {
                    light.y = 2. * f.lake[0] - light.y;
                }
                f.lights[i].pos_radius = light.with(offset.len() + 0.001);
            }
            bin(&mut f);
            for (i, &p) in samples.iter().enumerate() {
                let q = f.clip.project(p);
                let x = ((q.x + 1.) * 8.) as usize;
                let y = ((q.y + 1.) * 4.) as usize;
                assert_ne!(f.light_mask[case % 2][y][x] & (1 << i), 0);
            }
        }
    }
}
