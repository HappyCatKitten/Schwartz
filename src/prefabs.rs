//! Original reusable hard-surface parts. Each asset is baked into a single
//! indexed mesh per detail level, including its material regions.
use crate::math::*;
use crate::mesh::*;
use crate::noise::Rng;
use crate::scene::kind::*;

const PAINT: Finish = Finish(ONE, 6.);
const GLOW: Finish = Finish(ONE, 4.);
const GRATE: Finish = Finish(v(0.33, 0.345, 0.362), 7.);
const BRASS: Finish = Finish(v(0.74, 0.5, 0.25), 2.);
const TITANIUM: Finish = Finish(v(0.45, 0.46, 0.48), 2.);

fn radial(a: f32, r: f32, z: f32) -> V3 {
    v(a.cos() * r, a.sin() * r, z)
}
fn clamp(m: &mut Mesh, angle: f32, r: f32, z: f32, size: V3, f: Finish) {
    m.block(radial(angle, r, z), size, Quat::axis(Z, angle), f);
}
pub fn cable(m: &mut Mesh, a: V3, b: V3, sag: f32, r: f32, segments: usize, f: Finish) {
    let mut last = a;
    for i in 1..=segments {
        let t = i as f32 / segments as f32;
        let p = a.lerp(b, t) - Y * (4. * sag * t * (1. - t));
        m.tube(last, p, r, r, 5, false, f);
        last = p;
    }
}
fn gate(m: &mut Mesh, lod: u32) {
    let count = if lod == 2 { 48 } else { 112 };
    // Continuous load-bearing rings sit behind separate removable panels.
    for (r, w, z, d, f) in [
        (0.413, 0.092, 0., 0.059, IRON),
        (0.449, 0.012, 0.026, 0.032, STEEL),
        (0.375, 0.012, 0.031, 0.023, BRASS),
        (0.352, 0.019, -0.002, 0.045, TITANIUM),
        (0.34, 0.003, 0.019, 0.008, LIGHT),
        (0.468, 0.009, -0.013, 0.024, RUBBER),
    ] {
        m.arc(r, w, z, d, 0., TAU, count, f);
    }
    let mut rng = Rng(1478);
    for i in 0..28 {
        let start = TAU * (i as f32 + 0.036) / 28.;
        let end = TAU * (i as f32 + 0.966) / 28.;
        let mid = (start + end) * 0.5;
        let turns = if lod == 2 { 1 } else { 4 };
        let paint = if i % 7 == 3 || i % 7 == 4 {
            IVORY
        } else {
            Finish(ONE * rng.range(0.72, 1.05), 6.)
        };
        if i != 6 && i != 11 && i != 26 {
            m.arc(0.416, 0.047, 0.035, 0.019, start, end, turns, paint);
            m.arc(
                0.463,
                0.017,
                0.002,
                0.06,
                start + 0.005,
                end - 0.007,
                turns,
                TITANIUM,
            );
        }
        m.arc(
            0.358,
            0.006,
            0.025,
            0.005,
            start + 0.01,
            end - 0.01,
            turns,
            if i % 5 == 1 { BRASS } else { LIGHT },
        );
        clamp(m, mid, 0.378, 0.001, v(0.061, 0.021, 0.036), IRON);
        if lod == 2 {
            continue;
        }
        for angle in [start + 0.014, end - 0.014] {
            clamp(m, angle, 0.415, 0.0445, v(0.052, 0.003, 0.002), RUBBER);
            for rad in [0.399, 0.431] {
                let p = radial(angle, rad, 0.044);
                m.rod(p, p + Z * 0.0036, 0.0028, 6, STEEL);
            }
        }
        for j in 0..5 {
            let a = mid + (j as f32 - 2.) * 0.027;
            clamp(m, a, 0.457, 0.03, v(0.008, 0.006, 0.008), IRON);
            clamp(m, a, 0.348, 0.022, v(0.008, 0.0022, 0.003), RUBBER);
        }
        if i % 7 == 2 || i % 7 == 1 {
            clamp(m, mid, 0.415, 0.046, v(0.032, 0.04, 0.005), GRATE);
            for k in -3..=3 {
                clamp(
                    m,
                    mid + k as f32 * 0.012,
                    0.415,
                    0.05,
                    v(0.031, 0.0016, 0.003),
                    IRON,
                );
            }
        }
        if i % 4 == 0 {
            m.arc(0.48, 0.004, 0., 0.025, start - 0.013, end + 0.20, 7, BRASS);
        }
    }
    for i in 0..8 {
        let a = TAU * i as f32 / 8. + 0.036;
        let thick = if i % 2 == 0 { 1.24 } else { 0.86 };
        clamp(m, a, 0.419, 0., v(0.15, 0.047 * thick, 0.109), IRON);
        clamp(m, a, 0.418, 0.055, v(0.113, 0.037 * thick, 0.012), PAINT);
        clamp(m, a, 0.37, 0.061, v(0.027, 0.042 * thick, 0.014), TITANIUM);
        clamp(m, a, 0.452, 0.064, v(0.021, 0.037 * thick, 0.012), RUBBER);
        clamp(m, a, 0.453, 0.072, v(0.004, 0.024 * thick, 0.006), LIGHT);
        if lod == 2 {
            continue;
        }
        for sign in [-1., 1.] {
            clamp(
                m,
                a + sign * 0.064 * thick,
                0.428,
                0.01,
                v(0.128, 0.007, 0.092),
                STEEL,
            );
            let p = radial(a + sign * 0.085 * thick, 0.449, 0.04);
            m.rod(p, p + Z * 0.014, 0.008, 9, RUBBER);
            m.rod(p, p + Z * 0.016, 0.005, 6, BRASS);
        }
        m.rod(
            radial(a, 0.398, 0.054),
            radial(a, 0.398, 0.067),
            0.012,
            14,
            IRON,
        );
        m.rod(
            radial(a, 0.398, 0.067),
            radial(a, 0.398, 0.068),
            0.007,
            10,
            STEEL,
        );
    }
    for s in [-1., 1.] {
        let x = 0.37 * s;
        m.cuboid(v(x, -0.35, -0.018), v(0.089, 0.33, 0.138), IRON);
        m.block(
            v(x * 1.117, -0.307, 0.),
            v(0.039, 0.31, 0.126),
            Quat::axis(Z, 0.317 * s),
            PAINT,
        );
        m.cuboid(v(x, -0.454, 0.), v(0.207, 0.109, 0.21), TITANIUM);
        m.cuboid(v(x, -0.321, 0.065), v(0.069, 0.088, 0.011), GRATE);
        for i in 0..6 {
            m.cuboid(
                v(x, -0.287 - 0.012 * i as f32, 0.075),
                v(0.07, 0.0034, 0.01),
                IRON,
            );
        }
    }
    if lod < 2 {
        for (i, j, sag) in [
            (0, 1, 0.043),
            (1, 3, 0.086),
            (3, 4, 0.045),
            (0, 2, 0.123),
            (4, 5, 0.076),
        ] {
            let pt = |n: i32| radial(n as f32 * TAU / 8. + 0.036, 0.45, 0.073);
            for k in 0..2 {
                cable(m, pt(i), pt(j), sag + k as f32 * 0.014, 0.0017, 16, RUBBER);
            }
        }
        for i in 0..9 {
            let a = 0.6 + i as f32 * 0.307;
            let p = radial(a, 0.47, 0.);
            let tip = radial(a, 0.478 + rng.unit() * 0.061, 0.);
            m.rod(p, tip, 0.0011, 5, IRON);
            m.rod(tip, tip + Y * 0.003, 0.0018, 5, LIGHT);
        }
    }
}
fn crate_mesh(m: &mut Mesh, detailed: bool) {
    m.cuboid(ZERO, v(0.963, 0.934, 0.958), PAINT);
    for s in [-1., 1.] {
        m.cuboid(Y * (s * 0.455), v(0.991, 0.088, 0.99), IRON);
        m.cuboid(Y * (s * 0.394), v(0.98, 0.02, 0.98), RUBBER);
        m.cuboid(Z * (s * 0.482), v(0.63, 0.41, 0.014), IRON);
        m.cuboid(Z * (s * 0.49), v(0.55, 0.34, 0.012), TITANIUM);
        m.cuboid(X * (s * 0.475), v(0.034, 0.46, 0.61), GRATE);
        for t in [-1., 1.] {
            m.cuboid(v(s * 0.442, 0., t * 0.445), v(0.115, 1., 0.11), IRON);
            m.cuboid(v(s * 0.373, 0., t * 0.48), v(0.039, 0.97, 0.031), IVORY);
        }
        if detailed {
            m.cuboid(v(0., 0.315, s * 0.49), v(0.266, 0.07, 0.02), RUBBER);
            m.cuboid(v(0., 0.342, s * 0.496), v(0.264, 0.02, 0.01), STEEL);
            for k in -2..=2 {
                m.cuboid(
                    v(s * 0.496, 0., 0.095 * k as f32),
                    v(0.008, 0.45, 0.021),
                    IRON,
                );
                m.block(
                    v(0.094 * k as f32, -0.04, s * 0.497),
                    v(0.048, 0.19, 0.006),
                    Quat::axis(Z, -0.48),
                    if k % 2 == 0 { IVORY } else { ORANGE },
                );
            }
            for k in -3..=3 {
                m.cuboid(
                    v(0., s * 0.5, k as f32 * 0.109),
                    v(0.77, 0.009, 0.05),
                    TITANIUM,
                );
            }
        }
    }
}
fn pylon(m: &mut Mesh, detailed: bool) {
    for (y, r, h, f) in [
        (0.064, 0.129, 0.128, IRON),
        (0.165, 0.095, 0.08, TITANIUM),
        (0.325, 0.06, 0.25, PAINT),
        (0.48, 0.047, 0.06, IRON),
        (0.631, 0.025, 0.249, STEEL),
        (0.78, 0.041, 0.068, RUBBER),
        (0.843, 0.035, 0.062, LIGHT),
        (0.885, 0.044, 0.021, IRON),
        (0.951, 0.006, 0.117, TITANIUM),
    ] {
        m.rod(
            Y * (y - h * 0.5),
            Y * (y + h * 0.5),
            r,
            if detailed { 12 } else { 6 },
            f,
        );
    }
    m.cuboid(v(0., 0.32, 0.063), v(0.08, 0.164, 0.043), IRON);
    m.cuboid(v(0., 0.364, 0.086), v(0.048, 0.017, 0.004), ICE);
    for s in [-1., 1.] {
        m.rod(v(0.18 * s, 0., 0.), v(0.049 * s, 0.45, 0.), 0.015, 6, PAINT);
        m.rod(
            v(0., 0., 0.18 * s),
            v(0., 0.286, 0.049 * s),
            0.012,
            6,
            STEEL,
        );
        m.cuboid(v(0.076 * s, 0.653, 0.), v(0.108, 0.015, 0.017), IRON);
        m.cuboid(v(0.126 * s, 0.642, 0.), v(0.037, 0.025, 0.042), PAINT);
        m.cuboid(v(0.126 * s, 0.625, 0.), v(0.029, 0.01, 0.038), LIGHT);
        if detailed {
            m.rod(
                v(0.127 * s, 0.66, 0.),
                v(0.127 * s, 0.89 + s * 0.059, 0.),
                0.0026,
                5,
                RUBBER,
            );
            cable(
                m,
                v(0.127 * s, 0.65, 0.),
                v(0., 0.49, 0.028),
                0.065,
                0.0029,
                10,
                RUBBER,
            );
            for i in 0..5 {
                m.cuboid(
                    v(0., 0.267 + 0.014 * i as f32, 0.088),
                    v(0.052, 0.006, 0.008),
                    STEEL,
                );
            }
        }
    }
}
fn deck(m: &mut Mesh, detailed: bool) {
    m.cuboid(ZERO, v(0.99, 0.91, 0.99), IRON);
    m.cuboid(Y * 0.454, v(0.8, 0.092, 0.982), GRATE);
    for s in [-1., 1.] {
        m.cuboid(v(s * 0.45, 0.37, 0.), v(0.094, 0.26, 0.982), PAINT);
        m.cuboid(v(s * 0.415, 0.5, 0.), v(0.015, 0.005, 0.977), ORANGE);
        m.cuboid(v(s * 0.49, -0.19, 0.), v(0.025, 0.14, 0.982), TITANIUM);
        if detailed {
            for j in -1..=1 {
                m.cuboid(
                    v(s * 0.456, 0.5, j as f32 * 0.36),
                    v(0.061, 0.03, 0.015),
                    STEEL,
                );
            }
            for k in 0..4 {
                m.cuboid(
                    v(s * 0.31, 0.497, k as f32 * 0.263 - 0.395),
                    v(0.164, 0.012, 0.015),
                    TITANIUM,
                );
            }
        }
    }
}
/// Canonical geometry slot for each distance band. Reuse an identical LOD
/// in both the GPU upload and the instance batch.
pub(crate) fn shared_lod(kind: u32, lod: u32) -> u32 {
    match kind {
        BOX | LAMP | WIND | BEAM | STAIR => 0,
        GATE if lod == 1 => 0,
        CRATE | PYLON | PLATFORM if lod == 2 => 1,
        _ => lod,
    }
}
pub fn prop(kind: u32, lod: u32) -> Mesh {
    // The full gate is the largest procedural prop. Reserve the known
    // output of the fixed-size tessellation to avoid growing Wasm memory
    // through several simultaneous reallocations of vertex and index data.
    let mut m = match (kind, lod) {
        (GATE, 2) => Mesh::empty(15168, 23760),
        (GATE, _) => Mesh::empty(54372, 90132),
        _ => Mesh::default(),
    };
    let count = [48, 22, 10][lod as usize];
    let detail = lod == 0;
    match kind {
        BOX => m.cuboid(ZERO, ONE, BASE),
        SPHERE => m.sphere(ZERO, ONE * 0.5, count / 2, count, BASE),
        CYLINDER => m.rod(-Y * 0.5, Y * 0.5, 0.5, count, BASE),
        CONE => m.tube(-Y * 0.5, Y * 0.5, 0.5, 0., count, true, BASE),
        RING => m.torus(ZERO, 0.38, 0.12, count * 2, count / 2, BASE),
        GATE => gate(&mut m, lod),
        CRATE => crate_mesh(&mut m, detail),
        PYLON => pylon(&mut m, detail),
        PLATFORM => deck(&mut m, detail),
        CHARGE => {
            m.torus(ZERO, 0.376, 0.055, count, 8, STEEL);
            m.torus(ZERO, 0.327, 0.026, count, 6, GLOW);
            m.block(ZERO, ONE * 0.251, Quat::euler(v(27., 35., 45.)), GLOW);
            for s in [-1., 1.] {
                m.cuboid(Y * (s * 0.418), v(0.14, 0.155, 0.13), IRON);
                m.cuboid(Y * (s * 0.427), v(0.16, 0.025, 0.139), GLOW);
            }
        }
        LAMP => {
            m.rod(ZERO, Y * 0.08, 0.18, 12, IRON);
            m.rod(Y * 0.08, Y * 0.7, 0.042, 10, STEEL);
            m.rod(Y * 0.65, Y * 0.73, 0.132, 10, IRON);
            m.rod(Y * 0.73, Y * 0.94, 0.098, 12, GLOW);
            m.tube(Y * 0.94, Y, 0.144, 0.12, 12, true, IRON);
            for i in 0..4 {
                let (s, c) = (i as f32 * 0.5 * PI).sin_cos();
                let p = v(s * 0.107, 0., c * 0.107);
                m.rod(p + Y * 0.73, p + Y * 0.94, 0.009, 5, IRON);
            }
        }
        WIND => {
            m.rod(ZERO, Y, 0.009, 8, STEEL);
            m.rod(ZERO, Y * 0.18, 0.036, 9, IRON);
            m.rod(Y * 0.18, Y * 0.23, 0.031, 9, PAINT);
            m.rod(Y * 0.99, Y * 1.02, 0.015, 9, IRON);
            for i in 0..24 {
                let u = i as f32 / 23.;
                let f = Finish(if i == 4 || i == 5 { ONE * 1.5 } else { ONE }, -4.);
                let a = m.vertex(v(u * 0.44, 0.827 + 0.04 * u, 0.), Z, [u, 0.], f);
                m.vertex(v(u * 0.44, 0.974 - 0.043 * u, 0.), Z, [u, 1.], f);
                if i > 0 {
                    m.quad(a - 2, a, a + 1, a - 1);
                }
            }
        }
        BEAM => {
            m.cuboid(ZERO, v(0.22, 1., 0.7), IRON);
            for s in [-1., 1.] {
                m.cuboid(Z * (s * 0.418), v(1., 1., 0.164), PAINT);
            }
        }
        STAIR => {
            for i in 0..8 {
                let h = (i + 1) as f32 / 8.;
                let z = 0.4375 - i as f32 * 0.125;
                m.cuboid(v(0., h * 0.5 - 0.5, z), v(1., h, 0.1249), PAINT);
                m.cuboid(v(0., h - 0.503, z + 0.046), v(1., 0.008, 0.019), ORANGE);
            }
        }
        BARREL => {
            m.rod(-Y * 0.5, Y * 0.5, 0.474, count, PAINT);
            for k in [-0.48, -0.17, 0.17, 0.48] {
                m.rod(Y * (k - 0.019), Y * (k + 0.019), 0.5, count, IRON);
            }
            m.rod(-Y * 0.098, Y * 0.098, 0.476, count, IVORY);
            m.rod(v(0.25, 0.5, 0.), v(0.25, 0.533, 0.), 0.096, 8, STEEL);
        }
        _ => {}
    }
    m
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliased_lods_have_identical_vertices_and_indices() {
        for kind in BOX..=BARREL {
            for lod in 1..3 {
                let canonical = shared_lod(kind, lod);
                if lod == canonical {
                    continue;
                }
                let a = prop(kind, lod);
                let b = prop(kind, canonical);
                assert_eq!(a.verts.len(), b.verts.len(), "kind {kind}, band {lod}");
                assert!(
                    a.indices == b.indices && a.verts == b.verts,
                    "kind {kind}, band {lod}"
                );
            }
        }
    }
}
