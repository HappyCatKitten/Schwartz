//! Shared joinery and materials for the streets and towers.
use super::*;

pub const PITCH: f32 = 64.;
pub const DECK: f32 = 2.2;
pub const SUN: Finish = Finish(v(1., 0.70, 0.28), 3.);
pub const LAMP: Finish = Finish(v(1., 0.84, 0.56), 3.);
pub const GOLD: Finish = Finish(v(0.94, 0.66, 0.28), 2.);
pub const OCHRE: Finish = Finish(v(0.89, 0.55, 0.23), 1.);
pub const BRONZE: Finish = Finish(v(0.44, 0.27, 0.13), 2.);
pub const DARK: Finish = Finish(v(0.066, 0.112, 0.135), 5.);
pub const STEEL: Finish = Finish(v(0.12, 0.23, 0.24), 1.);
pub const SHADOW: Finish = Finish(v(0.19, 0.175, 0.155), 5.);
pub const ENAMEL: Finish = Finish(v(0.065, 0.31, 0.32), 1.);
pub const VERDIGRIS: Finish = Finish(v(0.19, 0.53, 0.50), 1.);
pub const CREAM: Finish = Finish(v(0.91, 0.827, 0.67), 5.);
pub const SAND: Finish = Finish(v(0.69, 0.58, 0.45), 5.);
pub const PEACH: Finish = Finish(v(0.83, 0.41, 0.245), 5.);
pub const WALL: Finish = Finish(ONE, 6.);

pub fn dim(f: Finish, gain: f32) -> Finish {
    Finish(f.0 * gain, f.1)
}

pub fn rand(x: i32, z: i32, salt: u32) -> u32 {
    let mut k =
        (x as u32).wrapping_mul(361_037_501) ^ (z as u32).wrapping_mul(1_597_334_677) ^ salt;
    k = (k ^ (k >> 16)).wrapping_mul(0x7feb352d);
    k = (k ^ (k >> 15)).wrapping_mul(0x846ca68b);
    k ^ (k >> 16)
}

pub fn item(kind: u32, position: V3, size: V3, yaw: f32, tint: V3, glow: f32) -> Actor {
    let mut actor = Actor::new(kind, position);
    actor.body = GHOST;
    actor.size = size;
    actor.rot.y = yaw;
    actor.mat = Surface {
        color: tint,
        glow,
        rough: 0.54,
        metal: 0.07,
        texture: -1,
    };
    // Radiating windows are part of the mesh, not a local light at its pivot.
    actor.range = 0.05;
    actor
}

pub fn detail(c: &mut Cell, a: Actor) -> Result<(), String> {
    c.push(a)?;
    Ok(())
}

pub fn paired(c: &mut Cell, a: Actor, distant: u32) -> Result<u32, String> {
    let local = c.push(a)?;
    let mut proxy = a;
    proxy.kind = distant;
    proxy.id = local;
    c.proxy(proxy)?;
    Ok(local)
}

// A rectangle in a wall plane. Rotate it to any building face.
pub fn panel(m: &mut Mesh, pt: V3, u: V3, w: V3, paint: Finish) {
    let dx = u * 0.5;
    let dy = w * 0.5;
    m.panel(
        [pt - dx - dy, pt + dx - dy, pt + dx + dy, pt - dx + dy],
        paint,
    );
}

pub fn ring(m: &mut Mesh, center: V3, radius: f32, width: f32, count: usize, f: Finish) {
    for i in 0..count {
        let spoke = |slot| {
            let a = TAU * slot as f32 / count as f32;
            v(a.cos(), a.sin(), 0.)
        };
        let u = spoke(i);
        let w = spoke(i + 1);
        m.panel(
            [
                center + u * (radius - width),
                center + u * radius,
                center + w * radius,
                center + w * (radius - width),
            ],
            f,
        );
    }
}

pub fn beam(m: &mut Mesh, a: V3, b: V3, width: f32, depth: f32, f: Finish) {
    let axis = b - a;
    m.block(
        (a + b) * 0.5,
        v(axis.len(), width, depth),
        Quat::axis(Z, axis.y.atan2(axis.x)),
        f,
    );
}

// Eight-sided silhouette with clipped corners. The top must also look
// finished from a high transit view.
pub fn drum(m: &mut Mesh, y: f32, height: f32, r: f32, end: f32, f: Finish) {
    let cut = 0.81;
    let path = [
        (1., cut),
        (cut, 1.),
        (-cut, 1.),
        (-1., cut),
        (-1., -cut),
        (-cut, -1.),
        (cut, -1.),
        (1., -cut),
    ];
    for i in 0..8 {
        let p = |j| {
            let (x, z) = path[j];
            v(x, 0., z)
        };
        let a = p(i);
        let b = p((i + 1) % 8);
        let lo = Y * y;
        let hi = Y * (y + height);
        m.panel([lo + b * r, lo + a * r, hi + a * end, hi + b * end], f);
    }
    let top = y + height;
    let k = m.vertex(Y * top, Y, [0.; 2], f);
    for &(x, z) in &path {
        m.vertex(v(x * end, top, z * end), Y, [0.; 2], f);
    }
    for i in 0..8 {
        m.tri(k, k + 1 + (i + 1) % 8, k + 1 + i);
    }
}

pub fn face(i: u32) -> (V3, V3) {
    let n = [Z, X, -Z, -X][i as usize];
    (Y.cross(n), n)
}

/// Move a local sub-assembly into the master mesh without duplicating
/// its vertices per triangle. All scales are positive.
pub fn append(m: &mut Mesh, other: &Mesh, p: V3, scale: V3, q: Quat) {
    let base = m.verts.len() as u32;
    for vertex in &other.verts {
        let mut b = *vertex;
        b.p = p + q.rotate(scale * vertex.p);
        b.n = q.rotate(vertex.n * scale.recip()).norm();
        m.verts.push(b);
    }
    m.indices.extend(other.indices.iter().map(|i| base + i));
}
