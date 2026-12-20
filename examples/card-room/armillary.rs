//! An unlit armillary sphere on the reverse side of Lightwell. The sources
//! behind the globe are unable to directly illuminate its camera-facing pole.
use super::{field, gallery, paint, Actor, Camera, Level, Mesh, BASE, GHOST};
use schwartz::{math::*, mesh::Finish, scene::Surface};
const CENTRE: V3 = v(0., 1.53, 1.10);
const GRAPHITE: Finish = Finish(v(0.08, 0.105, 0.155), 0.);
const ENAMEL: Finish = Finish(v(0.90, 0.92, 0.99), 0.);
const BRASS: Finish = Finish(v(1., 0.66, 0.26), 0.);
const WARM: Finish = Finish(v(1., 0.89, 0.66), 0.);

fn exhibit(level: &mut Level, m: Mesh, pos: V3, rot: V3, surface: Surface) -> Result<(), String> {
    let id = level.register(m)?;
    let mut a = Actor::new(id, pos);
    a.body = GHOST;
    a.size = ONE;
    a.mat = surface;
    a.rot = rot;
    level.scene.spawn(a)?;
    Ok(())
}
fn ticks(m: &mut Mesh, radius: f32, z: f32, width: f32, n: usize) {
    for k in 0..n {
        let major = k % 10 == 0;
        let angle = k as f32 * TAU / n as f32;
        let len = width
            * if major {
                0.91
            } else if k % 5 == 0 {
                0.62
            } else {
                0.25
            };
        let (s, c) = angle.sin_cos();
        m.block(
            v(c, s, 0.) * (radius + len * 0.5) + Z * z,
            v(len, if major { 0.011 } else { 0.0045 }, 0.0035),
            Quat::axis(Z, angle),
            if major { BRASS } else { GRAPHITE },
        );
    }
}
fn wheel(m: &mut Mesh, radius: f32, width: f32, depth: f32, marks: usize) {
    let inside = radius - width * 0.5;
    let rim = depth * 0.5;
    m.arc(radius, width, 0., depth, 0., TAU, 104, BASE);
    for r in [inside + 0.006, inside + width - 0.006] {
        m.torus(-Z * (rim - 0.001), r, 0.007, 112, 5, BRASS);
    }
    ticks(m, inside + 0.011, -rim, width - 0.022, marks);
    for j in 0..12 {
        let angle = j as f32 * TAU / 12. + PI / 12.;
        let (s, c) = angle.sin_cos();
        m.sphere(
            v(c, s, 0.) * (radius + width * 0.185) - Z * rim,
            ONE * 0.009,
            4,
            8,
            GRAPHITE,
        );
    }
}
// A pair of bearings must lie on the intersection of the two ring planes.
fn hinge(parent: V3, child: V3) -> V3 {
    let frame = Quat::euler(parent);
    let axis = frame.rotate(Z).cross(Quat::euler(child).rotate(Z)).norm();
    frame.conjugate().rotate(axis)
}
fn mounts(m: &mut Mesh, axis: V3, lo: f32, hi: f32, width: f32) {
    for side in [-axis, axis] {
        m.rod(lo * side, (hi + 0.045) * side, width, 16, BRASS);
        for p in [lo + 0.02, hi - 0.03, hi] {
            m.rod(side * p, side * (p + 0.02), width * 1.35, 20, GRAPHITE);
        }
        m.rod(
            side * (hi + 0.023),
            side * (hi + 0.039),
            width * 1.25,
            24,
            WARM,
        );
    }
}
pub(super) fn build() -> Result<Level, String> {
    let mut level = gallery(false)?;
    level.scene.camera = Camera::new(v(0., 1.45, -1.26), v(0., 1.48, 1.1), 54.);
    level.scene.settings[field::EXPOSURE] = 3.55;
    level.scene.settings[field::AO] = 0.58;
    level.scene.settings[field::BLOOM] = 0.055;
    let outer = v(-4., -7., 0.);
    let middle = v(48., -9., -21.);
    let inner = v(-16., 69., 29.);
    let pole = Quat::axis(Z, PI * 0.24);
    let ceramic = paint(ONE, 0.02, 0.61);
    let gold = paint(v(1., 0.73, 0.34), 0.31, 0.32);
    let mut m = Mesh::default();
    for (a, b, ra, rb, f) in [
        (0., 0.085, 0.61, 0.61, GRAPHITE),
        (0.085, 0.112, 0.61, 0.59, BRASS),
        (0.112, 0.176, 0.58, 0.56, BASE),
        (0.176, 0.21, 0.56, 0.49, GRAPHITE),
        (0.21, 0.24, 0.49, 0.47, BRASS),
        (0.24, 0.38, 0.47, 0.33, BASE),
        (0.38, 0.435, 0.34, 0.28, GRAPHITE),
        (0.435, 0.472, 0.29, 0.28, BRASS),
        (0.472, 0.511, 0.26, 0.22, GRAPHITE),
        (0.51, 0.63, 0.16, 0.13, WARM),
    ] {
        m.tube(Y * a, Y * b, ra, rb, 72, true, f);
    }
    for i in 0..64 {
        let (s, c) = (i as f32 * TAU / 64.).sin_cos();
        let outward = v(c, 0., s);
        m.rod(
            outward * 0.452 + Y * 0.241,
            outward * 0.325 + Y * 0.376,
            0.0145,
            6,
            ENAMEL,
        );
    }
    exhibit(&mut level, m, Z * CENTRE.z, ZERO, ceramic)?;
    let mut m = Mesh::default();
    wheel(&mut m, 0.887, 0.111, 0.122, 180);
    mounts(&mut m, hinge(outer, middle), 0.735, 0.945, 0.059);
    exhibit(&mut level, m, CENTRE, outer, ceramic)?;
    let mut m = Mesh::default();
    wheel(&mut m, 0.72, 0.08, 0.093, 120);
    mounts(&mut m, hinge(middle, inner), 0.534, 0.765, 0.041);
    exhibit(&mut level, m, CENTRE, middle, gold)?;
    let mut m = Mesh::default();
    m.arc(0.555, 0.052, 0., 0.101, 0., TAU, 84, BASE);
    m.torus(-0.049 * Z, 0.555, 0.008, 100, 6, BRASS);
    mounts(&mut m, pole.rotate(X), 0.38, 0.58, 0.025);
    exhibit(&mut level, m, CENTRE, inner, ceramic)?;
    let mut m = Mesh::default();
    m.sphere(ZERO, ONE * 0.39, 36, 64, BASE);
    for i in -3..=3 {
        let lat = i as f32 * PI / 8.;
        let center = Z * (lat.sin() * 0.39);
        let r = 0.39 * lat.cos();
        m.torus(
            center,
            r,
            if i == 0 { 0.011 } else { 0.0034 },
            72,
            6,
            if i == 0 { BRASS } else { GRAPHITE },
        );
    }
    for i in 0..8 {
        let start = m.verts.len();
        m.torus(ZERO, 0.39, 0.0025, 72, 5, BRASS);
        let q = Quat::axis(Z, PI * i as f32 / 8.) * Quat::axis(X, PI / 2.);
        for vertex in &mut m.verts[start..] {
            vertex.p = q.rotate(vertex.p);
            vertex.n = q.rotate(vertex.n);
        }
    }
    for side in [-Z, Z] {
        m.rod(side * 0.38, side * 0.411, 0.079, 40, GRAPHITE);
        m.rod(side * 0.409, side * 0.428, 0.061, 40, BRASS);
        m.rod(side * 0.42, side * 0.47, 0.034, 16, GRAPHITE);
    }
    let axis = pole * Quat::axis(Y, PI * 0.5);
    for vertex in &mut m.verts {
        vertex.p = axis.rotate(vertex.p);
        vertex.n = axis.rotate(vertex.n);
    }
    exhibit(&mut level, m, CENTRE, inner, ceramic)?;
    Ok(level)
}

#[test]
fn purely_reflective_exhibit() -> Result<(), String> {
    let base = gallery(false)?.scene.actors.len();
    let level = Level::decode(&build()?.encode()?)?;
    assert_eq!(level.scene.actors.len(), base + 5);
    for actor in &level.scene.actors[base..] {
        assert_eq!(actor.mat.glow, 0.);
        assert!(actor.pos.z < 2.);
    }
    Ok(())
}
