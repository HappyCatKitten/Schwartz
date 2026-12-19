//! Instanced vegetation. An evergreen uses branch cards near the camera,
//! then a small set of intersecting crown silhouettes at a distance.
use crate::math::*;
use crate::mesh::*;
use crate::noise::*;
use crate::scene::{field, kind::*, Surface};
use crate::terrain::*;

/// Both meshes and distant cutouts use the same silhouette. Spruce boughs
/// grow in whorls, shortening and turning upwards near the leader.
fn crown(t: f32) -> f32 {
    (1. - t).powf(0.66) * (0.38 + 0.16 * smooth(0., 0.17, t))
}

pub fn fir(lod: u32) -> Mesh {
    let mut m = Mesh::default();
    if lod == 2 {
        // Each side of the atlas contains a different side-on view. The
        // narrow cards keep transparent overdraw down for large forests.
        for (i, d) in [X, Z].into_iter().enumerate() {
            let k = m.verts.len() as u32;
            for (s, y) in [(-1., 0.), (1., 0.), (1., 1.), (-1., 1.)] {
                let p = d * (s * 0.57) + Y * y;
                let uv = [i as f32 * 0.5 + 0.25 * (s + 1.), 1. - y];
                let n = (s * d + Y * 1.25).norm();
                m.vertex(p, n, uv, Finish(ONE, -6.));
            }
            m.quad(k, k + 1, k + 2, k + 3);
        }
        return m;
    }

    let mut rng = Rng(217);
    let wood = Finish(v(0.33, 0.247, 0.182), -7.);
    m.tube(
        -Y * 0.035,
        Y * 0.993,
        0.047,
        0.0015,
        if lod == 0 { 10 } else { 5 },
        false,
        wood,
    );
    let tiers = 22;
    for i in 0..tiers {
        let t = i as f32 / tiers as f32;
        let y = 0.15 + t * 0.826 + rng.range(-0.013, 0.013);
        let radius = crown(t) * rng.range(0.88, 1.08);
        let spin = rng.unit() * TAU;
        let count = if i < 15 { 6 } else { 5 };
        for j in 0..count {
            let angle = spin + (j as f32 + rng.range(-0.28, 0.28)) * TAU / count as f32;
            let (s, c) = angle.sin_cos();
            let d = v(c, 0., s);
            let across = v(-s, 0., c);
            let len = radius * rng.range(0.69, 1.18);
            let root = Y * (y + rng.range(-0.014, 0.014));
            let dy = -(1. - t) * rng.range(0.009, 0.078) + 0.029 * t;
            let tip = root + d * len + Y * dy;
            let elbow = root.lerp(tip, 0.59) - Y * (0.064 * len);
            let tint = rng.range(0.86, 1.12) * (0.87 + 0.13 * t);
            let roll = rng.range(-0.088, 0.088);
            // Keep the main branch positions between LODs. A thinner,
            // canted second card gives each close bough volume side-on.
            if lod == 1 && j % 3 == 1 {
                continue;
            }
            let deck = across * 0.55 + Y * roll;
            let cross = across * 0.18 + Y * (0.114 + 0.38 * roll);
            let planes = if lod == 0 {
                [deck, cross]
            } else {
                [deck * 1.26 + Y * 0.13, ZERO]
            };
            for w in planes.into_iter().take(if lod == 0 { 2 } else { 1 }) {
                let base = m.verts.len() as u32;
                for (u, p) in [(0., root), (0.59, elbow), (1., tip)] {
                    for side in [-1., 1.] {
                        let at = p + w * (side * len);
                        let n = (d * 0.81 + Y * (0.79 + 0.99 * u) + across * side * 0.65).norm();
                        let albedo = ONE * (tint * (0.56 + 0.48 * u));
                        m.vertex(at, n, [0.5 + 0.5 * side, 1. - u], Finish(albedo, -3.));
                    }
                }
                m.quad(base, base + 1, base + 3, base + 2);
                m.quad(base + 2, base + 3, base + 5, base + 4);
            }
        }
    }
    // A slim current-year shoot extends past the last whorl.
    for d in [X, Z] {
        let k = m.verts.len() as u32;
        for (s, t) in [(-1., 0.), (1., 0.), (1., 1.), (-1., 1.)] {
            let p = Y * (0.923 + t * 0.082) + d * (s * 0.046);
            m.vertex(
                p,
                (s * d + Y * 2.7).norm(),
                [s * 0.5 + 0.5, 1. - t],
                Finish(ONE, -3.),
            );
        }
        m.quad(k, k + 1, k + 2, k + 3);
    }
    m
}

/// A small cup of petals. Bright pollen is visible at the centre, with
/// one raised vertex per petal and a lower notch between neighbouring petals.
fn flower(m: &mut Mesh, tip: V3, hue: V3, spin: f32, lod: u32) {
    let count = if lod == 0 { 10 } else { 6 };
    let k = m.vertex(tip, Y, [0.5, 1.], Finish(v(1., 0.68, 0.12), -5.));
    for i in 0..count {
        let (s, c) = (spin + TAU * i as f32 / count as f32).sin_cos();
        let outward = v(c, 0., s);
        let rim = if i % 2 == 0 { 0.034 } else { 0.021 };
        let p = tip + outward * rim + Y * (rim * 0.52);
        let n = (Y - outward * 0.49).norm();
        m.vertex(p, n, [0.5, 1.], Finish(hue, -5.));
        m.tri(k, k + 1 + i, k + 1 + (i + 1) % count);
    }
}

/// Alternating grains make a slender seed head at the end of a grass stem.
fn spike(m: &mut Mesh, tip: V3, lean: V3, edge: V3, col: V3) {
    let step = Y * 0.013 + lean * 0.035;
    for i in 0..6 {
        let side = if i % 2 == 0 { 1. } else { -1. };
        let p = tip + step * i as f32;
        let width = edge * (side * (1. - 0.1 * i as f32));
        let k = m.vertex(p, Y, [0., 1.], Finish(col * 0.77, -5.));
        m.vertex(p + width + step * 2.7, Y, [1., 1.], Finish(col, -5.));
        m.vertex(
            p + step * 1.7 - width * 0.37,
            Y,
            [0.5, 1.],
            Finish(col * 0.91, -5.),
        );
        m.tri(k, k + 1, k + 2);
    }
}

pub fn tufts(lod: u32, flowers: bool) -> Mesh {
    let mut m = Mesh::default();
    let mut rng = Rng(if flowers { 6521 } else { 324 });
    let blades = if flowers { [12, 7, 3] } else { [72, 27, 11] };
    let mut clump = ZERO;
    for i in 0..blades[lod as usize] {
        if i % 4 == 0 || flowers || lod > 0 {
            clump = rng.disc(0.5);
        }
        let p = clump + rng.disc(0.057) - Y * 0.058;
        let seed = !flowers && lod < 2 && i % 16 == 0;
        let stem = flowers || seed;
        let lean = (clump * 0.17 + rng.disc(0.169)) * if stem { 0.58 } else { 1. };
        let height = if stem {
            rng.range(0.37, 0.52)
        } else {
            rng.range(0.16, 0.395)
        };
        let width = if stem {
            0.004
        } else {
            [0.009, 0.015, 0.024][lod as usize]
        };
        let axis = rng.disc(1.).norm();
        let edge = axis * (width * rng.range(0.69, 1.31));
        let green = v(0.34, 0.445, 0.129).lerp(v(0.74, 0.60, 0.245), rng.unit().powi(3));
        let tip = green.lerp(v(0.89, 0.79, 0.38), rng.range(0.09, 0.54));
        let n = (Y * 0.79 + lean.norm() * 0.43).norm();
        let k = m.vertex(p - edge, n, [0., 0.], Finish(green * 0.64, -2.));
        m.vertex(p + edge, n, [1., 0.], Finish(green * 0.64, -2.));
        let mut last = k;
        if lod == 0 || stem {
            // Short stalks arch outwards from their shared root.
            let segments = if stem { 2 } else { 3 };
            for ring in 1..segments {
                let t = ring as f32 / segments as f32;
                let mid = p + Y * (height * t) + lean * (t * t);
                let w = edge * (1. - t * t * 0.78);
                let shade = Finish(green * (0.78 + 0.38 * t), -2.);
                let next = m.vertex(mid - w, n, [0., t], shade);
                m.vertex(mid + w, n, [1., t], shade);
                m.quad(last, last + 1, next + 1, next);
                last = next;
            }
        }
        let end = p + Y * height + lean;
        let apex = m.vertex(end, n, [0.5, 1.], Finish(tip, -2.));
        m.tri(last, last + 1, apex);
        if flowers {
            let hue = if i % 3 == 0 {
                v(0.99, 0.76, 0.26)
            } else {
                v(0.865, 0.66, 1.)
            };
            flower(&mut m, end, hue, rng.unit() * TAU, lod);
        } else if seed {
            spike(&mut m, end, lean, axis * 0.016, v(0.91, 0.76, 0.41));
        }
    }
    m
}

pub use crate::scene::Scatter;
pub fn cover(g: &Ground, density: [f32; 3], water: f32) -> Vec<Scatter> {
    let [trees, grass, rock] = density;
    let mut result = Vec::new();
    if g.kind == VOID {
        return result;
    }
    let range = g.is_range();
    let apron =
        |p: V3, margin: f32| range && p.x.abs() < 14. + margin && (p.z - 6.).abs() < 14. + margin;
    // The range's stage seed selects its terrain, with a fixed forest layout.
    let seed = if range { 0 } else { g.seed };
    let mut rng = Rng(seed ^ 87213);
    if trees > 0. {
        for i in 0..(21500. * trees) as u32 {
            let radius = if i < 3200 { 143. } else { 420. };
            let mut p = rng.disc(radius);
            if apron(p, 3.) {
                continue;
            }
            if p.horiz().len() < 12. || (p.x.abs() < 18. && p.z < 12. && p.z > -56.) {
                continue;
            }
            if g.path(p.x, p.z) > 0.09 || (p.x - trail(p.z)).abs() < 3.2 && p.z.abs() < 42. {
                continue;
            }
            let n = noise(p.x * 0.041, p.z * 0.041);
            let cluster = noise(p.x * 0.016 + 1., p.z * 0.016);
            if n * 0.6 + cluster * 0.93 + rng.unit() * 0.39 < 0.24 {
                continue;
            }
            p.y = g.height(p.x, p.z) - 0.25;
            if p.y < water + 0.46 || p.y > 88. + n * 28. || g.normal(p.x, p.z, 1.5).y < 0.68 {
                continue;
            }
            let distance = p.horiz().len();
            let woods = smooth(47., 109., distance);
            let h = rng.range(4.5, 14.4)
                * (0.94 + n * 0.33)
                * (1. - 0.39 * smooth(38., 102., distance) + 0.09 * woods);
            let w = h * rng.range(0.265, 0.46) * (1. + 0.26 * woods);
            let mat = Surface {
                color: v(0.95, 1., 1.) * rng.range(0.72, 1.15),
                ..Surface::default()
            };
            result.push(Scatter {
                kind: FIR,
                pos: p,
                size: v(w, h, w),
                rot: Quat::axis(Y, rng.unit() * TAU),
                mat,
            });
        }
        // Saplings take root beside mature trees in the valley. Keep this
        // stream independent so it cannot change the path or rock placements.
        let mut saplings = Rng(seed ^ 218373);
        for i in 0..result.len() {
            let parent = result[i];
            let d = parent.pos.horiz().len();
            if !(74.0..325.).contains(&d) {
                continue;
            }
            let mut p = parent.pos + saplings.disc(5.7);
            p.y = g.height(p.x, p.z) - 0.25;
            if p.y < water + 0.46 || p.y > 97. || g.normal(p.x, p.z, 1.5).y < 0.56 {
                continue;
            }
            let h = parent.size.y * saplings.range(0.48, 0.85);
            let w = h * saplings.range(0.39, 0.56);
            result.push(Scatter {
                pos: p,
                size: v(w, h, w),
                rot: Quat::axis(Y, saplings.unit() * TAU),
                ..parent
            });
        }
    }
    if rock > 0. {
        for i in 0..(4800. * rock) as u32 {
            let scale = if i < 2600 {
                27.
            } else if i < 3550 {
                58.
            } else {
                174.
            };
            let mut p = rng.disc(scale);
            let size = if scale == 27. {
                0.04 + 0.28 * rng.unit().powi(4)
            } else {
                0.47 + scale * 0.045 * rng.unit().powi(3)
            };
            if apron(p, size) {
                continue;
            }
            if size > 0.4 && p.x.abs() < 7. && p.z > -18. && p.z < 26. {
                continue;
            }
            p.y = g.height(p.x, p.z);
            if p.y < water - 0.8 * size {
                continue;
            }
            let mat = Surface {
                color: ONE * rng.range(0.63, 1.14),
                ..Surface::texture(if g.kind == BADLANDS {
                    5
                } else if i % 3 == 0 {
                    0
                } else {
                    4
                })
            };
            let mut stone = Scatter {
                kind: if i % 2 == 0 { SLAB } else { BOULDER },
                pos: p,
                size: v(1., rng.range(0.34, 0.95), rng.range(0.68, 1.52)) * size,
                rot: Quat::euler(v(
                    rng.range(-42., 42.),
                    rng.range(0., 360.),
                    rng.range(-18., 18.),
                )),
                mat,
            };
            if g.kind == BADLANDS {
                // Leave room for the recovery stairs below the canyon course.
                if size > 0.6 && p.x > -10. && p.x < 6. && p.z > -56. && p.z < 11. {
                    continue;
                }
                // Scree collects at the foot of a cliff. Preserve the larger
                // collision proxies inside the original playable corridor.
                if (p.horiz().len2() > 1600. || stone.size.y < 0.61)
                    && g.normal(p.x, p.z, 0.75).y < 0.62
                {
                    continue;
                }
                stone.mat.color = stone.mat.color * v(1.24, 1.12, 1.04);
            }
            result.push(stone);
        }
    }
    if grass > 0. {
        for _ in 0..(19800. * grass) as u32 {
            let mut p = rng.disc(41.);
            if apron(p, 0.47) {
                continue;
            }
            p.y = g.height(p.x, p.z);
            if p.y < water + 0.25 || g.path(p.x, p.z) > rng.range(0.04, 0.6) {
                continue;
            }
            let n = g.normal(p.x, p.z, 0.4);
            if n.y < 0.59 {
                continue;
            }
            let patch = noise(p.x * 0.28, p.z * 0.28);
            if patch + rng.unit() * 0.68 < -0.105 {
                continue;
            }
            let h = (0.94 + patch * 0.43) * rng.range(0.72, 1.27);
            let tint = v(0.97, 1.03, 0.97).lerp(
                v(1.2, 1.04, 0.82),
                saturate(noise(p.x * 0.13, p.z * 0.13) * 1.24 + 0.35),
            );
            let mat = Surface {
                color: tint * rng.range(0.83, 1.07),
                ..Surface::default()
            };
            let q = Quat {
                xyz: Y.cross(n) / (2. + 2. * n.y).sqrt(),
                w: ((1. + n.y) * 0.5).sqrt(),
            } * Quat::axis(Y, rng.unit() * TAU);
            result.push(Scatter {
                kind: if rng.unit() < 0.042 { FLOWERS } else { GRASS },
                pos: p,
                size: v(1., h, 1.),
                rot: q,
                mat,
            });
        }
    }
    result
}
pub fn density(s: &crate::scene::Settings) -> [f32; 3] {
    let scree = if cfg!(feature = "scans") {
        s[field::SCREE]
    } else {
        0.
    };
    [s[field::FOREST], s[field::MEADOW], scree].map(|a| a.clamp(0., 2.))
}
const RES: usize = 512;

/// Stroke tapered, antialiased twigs into a square RGBA texture. Retain the
/// strongest coverage at intersections so pinholes survive downsampling.
struct Sprig<'a>(&'a mut [u8]);
impl Sprig<'_> {
    fn line(&mut self, a: V3, b: V3, radius: f32, color: V3) {
        let steps = (b - a).len().ceil().max(1.) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let p = a.lerp(b, t);
            let r = (radius * (1. - 0.79 * t)).max(0.61);
            let d = r.ceil() as i32;
            let x = p.x.round() as i32;
            let y = p.y.round() as i32;
            for j in (y - d).max(0)..=(y + d).min(RES as i32 - 1) {
                for k in (x - d).max(0)..=(x + d).min(RES as i32 - 1) {
                    let dist = ((p.x - k as f32).powi(2) + (p.y - j as f32).powi(2)).sqrt();
                    let alpha = (255. * saturate(r + 0.58 - dist)) as u8;
                    let idx = (j as usize * RES + k as usize) * 4;
                    if alpha == 0 || self.0[idx + 3] > alpha {
                        continue;
                    }
                    self.0[idx..idx + 4].copy_from_slice(&[
                        color.x as u8,
                        color.y as u8,
                        color.z as u8,
                        alpha,
                    ]);
                }
            }
        }
    }

    fn bough(&mut self, rng: &mut Rng) {
        let bark = v(78., 56., 39.);
        self.line(v(256., 511., 0.), v(256., 17., 0.), 4.6, bark);
        for j in 0..25 {
            let h = j as f32 / 25.;
            let s = if j % 2 == 0 { 1. } else { -1. };
            let a = v(256., 463. - h * 399. + rng.range(-10., 10.), 0.);
            let width = rng.range(119., 208.) * (1. - h * 0.86);
            let length = rng.range(78., 168.) * (1. - h * 0.74);
            let b = a + v(s * width, -length, 0.);
            let color = v(64., 95., 66.) * rng.range(0.74, 1.19);
            self.line(a, b, 1.95, bark);
            // Needle groups fork from either side of the secondary stem.
            for i in 0..10 {
                let t = 0.11 + 0.093 * i as f32;
                let side = if i % 2 == 0 { 1. } else { -1. };
                let base = a.lerp(b, t);
                let scale = (1. - 0.39 * h) * (1. - 0.44 * t);
                let twig = base
                    + v(s * (31. + side * 20.), -28. + side * 26., 0.)
                        * (scale * rng.range(0.49, 1.16));
                let tip = color.lerp(v(110., 135., 74.), 0.22 * t);
                self.line(base, twig, 1.65, color);
                for k in 0..20 {
                    let u = k as f32 / 20.;
                    let p = base.lerp(twig, u);
                    let dir = v(s * rng.range(-5., 14.), rng.range(-16., 6.), 0.);
                    self.line(p, p + dir, 1.1, tip * rng.range(0.77, 1.24));
                }
            }
        }
        for _ in 0..39 {
            let p = v(256., rng.range(22., 64.), 0.);
            self.line(
                p,
                p + v(rng.range(-13., 13.), -rng.range(10., 21.), 0.),
                1.3,
                v(86., 113., 67.),
            );
        }
    }

    fn tree(&mut self, rng: &mut Rng, x: f32) {
        let bark = v(61., 47., 36.);
        self.line(v(x, 511., 0.), v(x, 6., 0.), 9.3, bark);
        for j in 0..23 {
            let h = j as f32 / 23.;
            let start = 436. - h * 407. + rng.range(-4., 4.);
            let radius = crown(h) * 212. * rng.range(0.88, 1.08);
            for s in [-1., 1.] {
                for layer in 0..2 {
                    let a = v(x, start + rng.range(-5., 5.), 0.);
                    let width = (radius * rng.range(0.67, 1.08)).min(108.)
                        * if layer == 0 { 1. } else { 0.62 };
                    let dy = rng.range(7., 36.) * (1. - h) - 15. * h;
                    let b = a + v(width * s, dy, 0.);
                    let mid = a.lerp(b, 0.61) + Y * (0.122 * width);
                    let color = v(48., 77., 55.) * (rng.range(0.77, 1.19) * (0.78 + 0.29 * h));
                    self.line(a, mid, 2.1, bark);
                    self.line(mid, b, 1.8, color);
                    for i in 0..21 {
                        let t = i as f32 / 20.;
                        let p = if t < 0.61 {
                            a.lerp(mid, t / 0.61)
                        } else {
                            mid.lerp(b, (t - 0.61) / 0.39)
                        };
                        let q = p + v(s * rng.range(2., 11.), rng.range(-13., 17.) - 6. * t, 0.);
                        let green = color * (0.63 + 0.62 * t);
                        self.line(p, q, 2.1, green);
                        for _ in 0..7 {
                            let twig = p.lerp(q, rng.unit());
                            let tip = twig + v(s * rng.range(-4., 6.), rng.range(-6., 4.), 0.);
                            self.line(twig, tip, 1.68, green * rng.range(0.71, 1.42));
                        }
                    }
                }
            }
        }
    }
}

/// Rasterize once at startup. The neutral green under transparent texels
/// keeps hardware-generated mipmaps from darkening the cutout edges.
pub fn atlas() -> Vec<u8> {
    let mut pixels = vec![[53u8, 79, 56, 0]; 2 * RES * RES].into_flattened();
    let mut rng = Rng(9903);
    let (a, b) = pixels.split_at_mut(RES * RES * 4);
    Sprig(a).bough(&mut rng);
    Sprig(b).tree(&mut rng, 128.);
    Sprig(b).tree(&mut rng, 384.);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vegetation_lods_validate_and_reduce_geometry() {
        let mut previous = [usize::MAX; 3];
        for lod in 0..3 {
            for (bucket, m) in [fir(lod), tufts(lod, false), tufts(lod, true)]
                .into_iter()
                .enumerate()
            {
                assert!(m.indices.len() < previous[bucket]);
                previous[bucket] = m.indices.len();
                assert!(!m.verts.is_empty() && !m.indices.is_empty());
                assert!(m.indices.iter().all(|&i| (i as usize) < m.verts.len()));
                for vert in m.verts {
                    assert!(vert.p.finite() && vert.n.finite() && vert.tint.finite());
                    assert!(vert.uv.iter().all(|v| (0.0..=1.).contains(v)));
                }
            }
        }
    }

    #[test]
    fn atlas_keeps_open_space_between_spruce_views() {
        let pixels = atlas();
        let bytes = RES * RES * 4;
        assert_eq!(pixels.len(), 2 * bytes);
        for y in 0..RES {
            let seam = bytes + (y * RES + RES / 2) * 4;
            assert_eq!(pixels[seam + 3], 0);
        }
        for layer in pixels.chunks_exact(bytes) {
            assert!(layer.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
            assert!(layer.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
        }
    }

    #[cfg(all(feature = "levels", feature = "worlds"))]
    #[test]
    fn range_surface_stays_flat_and_clear_of_scatter() {
        let scene = crate::scene::Scene::new(STAGE);
        let g = &scene.ground;
        assert!(!g.is_flat());
        for x in -13..=13 {
            for z in -7..=19 {
                assert_eq!(g.height(x as f32, z as f32), 0.);
            }
        }
        let scenery = cover(g, density(&scene.settings), -1000.);
        assert!(!scenery.is_empty());
        assert!(scenery
            .iter()
            .all(|s| s.pos.x.abs() >= 14. || (s.pos.z - 6.).abs() >= 14.));
        let ridge = g.height(-210., -700.);
        assert!(ridge > 150.);
        let level = crate::level::Level {
            scene,
            meshes: Vec::new(),
        };
        let restored = crate::level::Level::decode(&level.encode().unwrap()).unwrap();
        assert!(restored.scene.ground.is_range());
        assert_eq!(restored.scene.ground.height(-210., -700.), ridge);
    }
}
