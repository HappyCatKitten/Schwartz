//! Fixed-step rigid bodies with sphere/OBB narrow phase, face clipping,
//! Coulomb friction and a sequential impulse contact solver.
//! Units are metres, kilograms and seconds.
use crate::math::*;
#[cfg(feature = "chaos_channels")]
pub use crate::runtime::chaos_channels::OverlapEvent;
use crate::scene::{kind::*, Actor, DYNAMIC};
use crate::terrain::{Ground, VOID};

#[cfg(feature = "partition")]
mod partition;

#[cfg(feature = "checkpoint")]
#[path = "checkpoint/physics.rs"]
mod saved;

pub const STEP: f32 = 1. / 90.;
const SLOP: f32 = 0.003;
const SKIN: f32 = 0.009;

#[cfg(feature = "chaos_capsules")]
pub(crate) mod capsule;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sphere(f32),
    Box(V3),
    /// Radius and distance from the centre to each end cap centre on local Y.
    #[cfg(feature = "chaos_capsules")]
    Capsule(f32, f32),
}
/// Optional integration coefficients for imported rigid bodies. Retention
/// factors are computed once for the fixed timestep when the body is added.
#[cfg(feature = "chaos")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MotionProfile {
    pub gravity_scale: f32,
    pub linear_retention: f32,
    pub angular_retention: f32,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Body {
    pub actor: usize,
    pub shape: Shape,
    pub p: V3,
    pub q: Quat,
    pub velocity: V3,
    pub spin: V3,
    pub inv_mass: f32,
    pub friction: f32,
    pub restitution: f32,
    inv_tensor: V3,
    pub extent: V3,
    pub axes: [V3; 3],
    pub enabled: bool,
    pub offset: V3,
    pub local_q: Quat,
    pub sleep: u16,
    #[cfg(feature = "chaos")]
    pub(crate) profile: Option<MotionProfile>,
}
pub const STATIC: usize = usize::MAX;
impl Body {
    pub fn new(actor: usize, p: V3, q: Quat, shape: Shape, mass: f32) -> Self {
        let inv_mass = if mass > 0. { 1. / mass } else { 0. };
        let inv_tensor = match shape {
            #[cfg(feature = "chaos_capsules")]
            Shape::Capsule(r, h) => capsule::inverse_tensor(r, h, inv_mass),
            Shape::Sphere(r) => ONE * (2.5 * inv_mass / (r * r)),
            Shape::Box(h) => {
                let d = h * h;
                v(d.y + d.z, d.x + d.z, d.x + d.y).recip() * (3. * inv_mass)
            }
        };
        let mut b = Self {
            actor,
            shape,
            p,
            q,
            velocity: ZERO,
            spin: ZERO,
            inv_mass,
            inv_tensor,
            friction: 0.66,
            restitution: 0.18,
            extent: ZERO,
            axes: q.axes(),
            enabled: true,
            offset: ZERO,
            local_q: Quat::IDENTITY,
            sleep: 0,
            #[cfg(feature = "chaos")]
            profile: None,
        };
        b.bounds();
        b
    }
    pub fn from_actor(index: usize, a: &Actor) -> Self {
        let size = a.size.max(ONE * 0.05);
        let shape = if a.shape == 2 || a.shape == 0 && (a.kind == SPHERE || a.kind == CHARGE) {
            Shape::Sphere(size.max_component() * 0.5)
        } else {
            Shape::Box(size * 0.5)
        };
        let mut b = Self::new(
            index,
            a.pos,
            Quat::euler(a.rot),
            shape,
            if a.body == DYNAMIC { a.mass } else { 0. },
        );
        b.friction = a.friction;
        b.restitution = a.bounce;
        b
    }
    pub fn bounds(&mut self) {
        self.axes = self.q.axes();
        self.extent = match self.shape {
            #[cfg(feature = "chaos_capsules")]
            Shape::Capsule(r, h) => ONE * r + self.axes[1].abs() * h,
            Shape::Sphere(r) => ONE * r,
            Shape::Box(h) => {
                self.axes[0].abs() * h.x + self.axes[1].abs() * h.y + self.axes[2].abs() * h.z
            }
        };
    }
    pub fn dynamic(&self) -> bool {
        self.inv_mass > 0.
    }
    /// Parking an imported body leaves its shape and collision slot intact.
    /// Keep the exact mass and local inertia together for lossless resumption.
    #[cfg(feature = "chaos")]
    pub(crate) fn swap_mass_properties(&mut self, saved: &mut (f32, V3)) {
        std::mem::swap(&mut self.inv_mass, &mut saved.0);
        std::mem::swap(&mut self.inv_tensor, &mut saved.1);
        self.velocity = ZERO;
        self.spin = ZERO;
        self.sleep = 0;
    }
    pub(crate) fn inertia(&self, v: V3) -> V3 {
        self.q
            .rotate(self.inv_tensor * self.q.conjugate().rotate(v))
    }
    pub fn impulse(&mut self, j: V3, offset: V3) {
        if self.inv_mass == 0. {
            return;
        }
        self.velocity += j * self.inv_mass;
        self.spin += self.inertia(offset.cross(j));
        if self.sleep >= 50 && j.len2() * self.inv_mass * self.inv_mass > 0.018 {
            self.sleep = 0;
        }
    }
    pub fn point_speed(&self, offset: V3) -> V3 {
        self.velocity + self.spin.cross(offset)
    }
    fn projected(&self, axis: V3, h: V3) -> f32 {
        h.x * axis.dot(self.axes[0]).abs()
            + h.y * axis.dot(self.axes[1]).abs()
            + h.z * axis.dot(self.axes[2]).abs()
    }
    pub(crate) fn radius_mass(&self, offset: V3, dir: V3) -> f32 {
        self.inv_mass + self.inertia(offset.cross(dir)).cross(offset).dot(dir)
    }
}

/// Sphere overlap with an axis-aligned box, including tangency.
/// Pass the squared radius when querying many bounds with one sphere.
#[inline]
pub fn sphere_aabb(center: V3, radius_sq: f32, lo: V3, hi: V3) -> bool {
    // Physics bounds and query coordinates are finite. Explicit comparisons
    // allow packed min/max instructions without NaN fixups or axis-dependent
    // early exits. Keep the sum in x/y/z order for consistent tangencies.
    let nearest = |p: f32, lo: f32, hi: f32| {
        let q = if p < lo { lo } else { p };
        if q > hi {
            hi
        } else {
            q
        }
    };
    let displacement = center
        - v(
            nearest(center.x, lo.x, hi.x),
            nearest(center.y, lo.y, hi.y),
            nearest(center.z, lo.z, hi.z),
        );
    displacement.len2() <= radius_sq
}
/// Normal points out of B towards A. Positions are in world space.
#[derive(Clone, Copy, Default, Debug)]
pub struct Hit {
    pub point: V3,
    pub normal: V3,
    pub depth: f32,
}
fn sign(a: f32) -> f32 {
    if a < 0. {
        -1.
    } else {
        1.
    }
}
pub fn sphere_test(p: V3, r: f32, b: &Body) -> Option<Hit> {
    let dp = p - b.p;
    let (normal, depth) = match b.shape {
        #[cfg(feature = "chaos_capsules")]
        Shape::Capsule(radius, h) => {
            let axis = b.axes[1];
            let diff = dp - axis * dp.dot(axis).clamp(-h, h);
            let d = diff.len();
            if d > radius + r + SKIN {
                return None;
            }
            (if d > 1e-6 { diff / d } else { b.axes[0] }, r + radius - d)
        }
        Shape::Sphere(radius) => {
            let len2 = dp.len2();
            if len2 > (r + radius + SKIN).powi(2) {
                return None;
            }
            let d = len2.sqrt();
            (if d > 1.0e-6 { dp / d } else { Y }, r + radius - d)
        }
        Shape::Box(h) => {
            let local = b.q.conjugate().rotate(dp);
            let near = local.max(-h).min(h);
            let diff = local - near;
            let len2 = diff.len2();
            if len2 > (r + SKIN).powi(2) {
                return None;
            }
            if len2 > 1.0e-12 {
                let d = len2.sqrt();
                (b.q.rotate(diff / d), r - d)
            } else {
                let pen = h - local.abs();
                let (axis, t) = if pen.x.min(pen.y) > pen.z {
                    (2, pen.z)
                } else if pen.x < pen.y {
                    (0, pen.x)
                } else {
                    (1, pen.y)
                };
                (b.axes[axis] * sign(local.array()[axis]), r + t)
            }
        }
    };
    Some(Hit {
        point: p - normal * (r - 0.5 * depth),
        normal,
        depth,
    })
}

fn clip_polygon(input: &[V3], dest: &mut [V3; 12], center: V3, axis: V3, limit: f32) -> usize {
    if input.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut last = input[input.len() - 1];
    let mut dl = axis.dot(last - center) - limit;
    for &p in input {
        let d = axis.dot(p - center) - limit;
        if (d <= 0.) != (dl <= 0.) {
            dest[count] = last.lerp(p, dl / (dl - d));
            count += 1;
        }
        if d <= 0. {
            dest[count] = p;
            count += 1;
        }
        last = p;
        dl = d;
    }
    count
}
/// Clip the incident face against the four side planes of the reference face.
fn face_contacts(
    reference: &Body,
    other: &Body,
    axis: usize,
    outward: V3,
    normal: V3,
    emit: &mut impl FnMut(Hit),
) {
    let (Shape::Box(h), Shape::Box(g)) = (reference.shape, other.shape) else {
        return;
    };
    let mut incident = 0;
    for i in 1..3 {
        if outward.dot(other.axes[i]).abs() > outward.dot(other.axes[incident]).abs() {
            incident = i;
        }
    }
    let incident_axis = other.axes[incident];
    let c = other.p - incident_axis * (sign(incident_axis.dot(outward)) * g.array()[incident]);
    let u = (incident + 1) % 3;
    let v = (incident + 2) % 3;
    let x = other.axes[u] * g.array()[u];
    let y = other.axes[v] * g.array()[v];
    let mut a = [ZERO; 12];
    let mut b = [ZERO; 12];
    a[..4].copy_from_slice(&[c - x - y, c + x - y, c + x + y, c - x + y]);
    let mut n = 4;
    for j in [(axis + 1) % 3, (axis + 2) % 3] {
        let plane = reference.axes[j];
        n = clip_polygon(&a[..n], &mut b, reference.p, plane, h.array()[j]);
        n = clip_polygon(&b[..n], &mut a, reference.p, -plane, h.array()[j]);
    }
    for p in &a[..n] {
        let depth = h.array()[axis] - outward.dot(*p - reference.p);
        if depth >= -SKIN {
            emit(Hit {
                point: *p + outward * (0.5 * depth),
                normal,
                depth,
            });
        }
    }
}
fn edge_center(b: &Body, h: V3, axis: usize, dir: V3) -> V3 {
    let mut p = b.p;
    for j in [(axis + 1) % 3, (axis + 2) % 3] {
        p += b.axes[j] * (h.array()[j] * sign(b.axes[j].dot(dir)));
    }
    p
}
fn box_contacts(a: &Body, b: &Body, ha: V3, hb: V3, mut emit: impl FnMut(Hit)) {
    let dp = a.p - b.p;
    let mut best = f32::INFINITY;
    let mut best_idx = 0;
    let mut normal = ZERO;
    for idx in 0..15 {
        let axis = match idx {
            0..=2 => a.axes[idx],
            3..=5 => b.axes[idx - 3],
            _ => {
                let n = a.axes[(idx - 6) / 3].cross(b.axes[(idx - 6) % 3]);
                if n.len2() < 0.00001 {
                    continue;
                }
                n.norm()
            }
        };
        let d = dp.dot(axis);
        let overlap = a.projected(axis, ha) + b.projected(axis, hb) - d.abs();
        if overlap < -SKIN {
            return;
        }
        // Prefer a stable face manifold over a nearly parallel edge contact.
        if overlap + if idx >= 6 { 0.0015 } else { 0. } < best {
            best = overlap;
            best_idx = idx;
            normal = axis * sign(d);
        }
    }
    match best_idx {
        0..=2 => face_contacts(a, b, best_idx, -normal, normal, &mut emit),
        3..=5 => face_contacts(b, a, best_idx - 3, normal, normal, &mut emit),
        _ => {
            let i = (best_idx - 6) / 3;
            let j = (best_idx - 6) % 3;
            let pa = edge_center(a, ha, i, -normal);
            let pb = edge_center(b, hb, j, normal);
            let u = a.axes[i];
            let v = b.axes[j];
            let ab = pb - pa;
            let k = u.dot(v);
            let t =
                ((ab.dot(u) - k * ab.dot(v)) / (1. - k * k)).clamp(-ha.array()[i], ha.array()[i]);
            let s = (t * k - ab.dot(v)).clamp(-hb.array()[j], hb.array()[j]);
            emit(Hit {
                point: (pa + u * t + pb + v * s) * 0.5,
                normal,
                depth: best,
            });
        }
    }
}
fn contacts(a: &Body, b: &Body, mut emit: impl FnMut(Hit)) {
    match (a.shape, b.shape) {
        (Shape::Sphere(r), _) => {
            if let Some(h) = sphere_test(a.p, r, b) {
                emit(h);
            }
        }
        (_, Shape::Sphere(r)) => {
            if let Some(h) = sphere_test(b.p, r, a) {
                emit(Hit {
                    normal: -h.normal,
                    ..h
                });
            }
        }
        #[cfg(feature = "chaos_capsules")]
        (Shape::Capsule(r, h), _) => capsule::contacts(a, r, h, b, emit),
        #[cfg(feature = "chaos_capsules")]
        (_, Shape::Capsule(r, h)) => capsule::contacts(b, r, h, a, |hit| {
            emit(Hit {
                normal: -hit.normal,
                ..hit
            })
        }),
        (Shape::Box(ha), Shape::Box(hb)) => box_contacts(a, b, ha, hb, emit),
    }
}
fn terrain_contacts(a: &Body, g: &Ground, mut emit: impl FnMut(Hit)) {
    if g.kind == VOID && !g.has_heightfield() {
        return;
    }
    let mut check = |p: V3, r: f32| {
        let Some(floor) = g.collision_height(p.x, p.z) else {
            return;
        };
        if p.y > floor + r * 1.6 + SKIN {
            return;
        }
        let n = g.normal(p.x, p.z, 0.19);
        let depth = (floor - p.y) * n.y + r;
        if depth >= -SKIN {
            emit(Hit {
                point: p - n * r,
                normal: n,
                depth,
            });
        }
    };
    match a.shape {
        #[cfg(feature = "chaos_capsules")]
        Shape::Capsule(r, h) => {
            check(a.p - a.axes[1] * h, r);
            check(a.p + a.axes[1] * h, r);
            if h > r {
                check(a.p, r);
            }
        }
        Shape::Sphere(r) => check(a.p, r),
        Shape::Box(h) => {
            for i in 0..8 {
                let corner = v(
                    if i & 1 == 0 { h.x } else { -h.x },
                    if i & 2 == 0 { h.y } else { -h.y },
                    if i & 4 == 0 { h.z } else { -h.z },
                );
                check(a.p + a.q.rotate(corner), 0.);
            }
        }
    }
}

struct Contact {
    a: usize,
    b: usize,
    ra: V3,
    rb: V3,
    n: V3,
    required: f32,
    normal_mass: f32,
    friction: f32,
    normal_sum: f32,
    tangent_sum: V3,
}
impl Contact {
    fn new(bodies: &[Body], i: usize, j: usize, hit: Hit) -> Self {
        let a = &bodies[i];
        let b = &bodies[j];
        let ra = hit.point - a.p;
        let rb = hit.point - b.p;
        let n = hit.normal;
        let rel = (a.point_speed(ra) - b.point_speed(rb)).dot(n);
        let bounce = if rel < -1.1 {
            -rel * a.restitution.max(b.restitution)
        } else {
            0.
        };
        let bias = ((hit.depth - SLOP).max(0.) * 0.21 / STEP).min(3.);
        let required = bounce.max(bias) + hit.depth.min(0.) / STEP;
        let normal_mass = 1. / (a.radius_mass(ra, n) + b.radius_mass(rb, n)).max(1.0e-8);
        Self {
            a: i,
            b: j,
            ra,
            rb,
            n,
            required,
            normal_mass,
            friction: (a.friction * b.friction).sqrt(),
            normal_sum: 0.,
            tangent_sum: ZERO,
        }
    }
    fn solve(&mut self, bodies: &mut [Body]) {
        let a = &bodies[self.a];
        let b = &bodies[self.b];
        let rel = a.point_speed(self.ra) - b.point_speed(self.rb);
        let vn = self.n.dot(rel);
        let old = self.normal_sum;
        self.normal_sum = (old + (self.required - vn) * self.normal_mass).max(0.);
        let mut j = self.n * (self.normal_sum - old);
        let tangent = rel - self.n * vn;
        if tangent.len2() > 1.0e-10 {
            let axis = tangent.norm();
            let k = a.radius_mass(self.ra, axis) + b.radius_mass(self.rb, axis);
            let mut next = self.tangent_sum - tangent / k.max(1.0e-8);
            let limit = self.friction * self.normal_sum;
            if next.len2() > limit * limit {
                next = next.norm() * limit;
            }
            j += next - self.tangent_sum;
            self.tangent_sum = next;
        }
        bodies[self.a].impulse(j, self.ra);
        bodies[self.b].impulse(-j, self.rb);
    }
}

/// Immovable landscape proxies never have to be sorted on the simulation
/// clock. Store each proxy once, by its centre. Expand the query by the
/// largest proxy extent so that a tree on a cell edge is never missed.
#[derive(Default)]
struct FixedGrid {
    bins: Vec<Vec<usize>>,
    margin: f32,
    #[cfg(feature = "partition")]
    partition: partition::Partition,
}
impl FixedGrid {
    const N: usize = 40;
    fn cell(x: f32) -> usize {
        ((x * 0.125 + Self::N as f32 * 0.5).floor() as usize).min(Self::N - 1)
    }
    fn insert(&mut self, body: &Body, index: usize) {
        if self.bins.is_empty() {
            self.bins.resize_with(Self::N * Self::N, Vec::new);
        }
        let key = Self::cell(body.p.x) + Self::N * Self::cell(body.p.z);
        self.margin = self.margin.max(body.extent.x.max(body.extent.z));
        self.bins[key].push(index);
    }
    fn visit(&self, p: V3, r: f32, mut f: impl FnMut(usize)) {
        if !self.bins.is_empty() {
            let d = r + self.margin + SKIN;
            for z in Self::cell(p.z - d)..=Self::cell(p.z + d) {
                for x in Self::cell(p.x - d)..=Self::cell(p.x + d) {
                    for &idx in &self.bins[z * Self::N + x] {
                        f(idx);
                    }
                }
            }
        }
        #[cfg(feature = "partition")]
        self.partition.visit(p, r, f);
    }
}

pub struct Physics {
    #[cfg(feature = "chaos_channels")]
    pub(crate) channels: crate::runtime::chaos_channels::Channels,
    #[cfg(feature = "constraints")]
    pub constraints: crate::constraints::System,
    #[cfg(feature = "chaos")]
    excluded_pairs: std::collections::BTreeMap<(usize, usize), Vec<u32>>,
    pub bodies: Vec<Body>,
    pub moving: Vec<usize>,
    contacts: Vec<Contact>,
    order: Vec<usize>,
    fixed: FixedGrid,
    actor_indices: Vec<usize>,
    #[cfg(any(feature = "gameplay", test))]
    nearby: Vec<usize>,
    pub strongest_impact: f32,
    pub impact_position: V3,
}
impl Physics {
    pub fn new() -> Self {
        // Slot zero represents the immovable heightfield in solver constraints.
        let mut anchor = Body::new(STATIC, ZERO, Quat::IDENTITY, Shape::Sphere(1.), 0.);
        anchor.restitution = 0.05;
        anchor.friction = 0.83;
        Self {
            bodies: vec![anchor],
            #[cfg(feature = "chaos_channels")]
            channels: Default::default(),
            #[cfg(feature = "constraints")]
            constraints: Default::default(),
            #[cfg(feature = "chaos")]
            excluded_pairs: Default::default(),
            moving: Vec::new(),
            contacts: Vec::new(),
            order: Vec::new(),
            fixed: FixedGrid::default(),
            actor_indices: Vec::new(),
            #[cfg(any(feature = "gameplay", test))]
            nearby: Vec::new(),
            strongest_impact: 0.,
            impact_position: ZERO,
        }
    }
    /// Add a persistent body. Its index survives changes to the streamed world.
    pub fn add(&mut self, body: Body) -> usize {
        let idx = self.bodies.len();
        self.bodies.push(body);
        #[cfg(feature = "partition")]
        let idx = if self.fixed.partition.recording {
            // Generated by colliders::attach. Index all new parts in one pass.
            debug_assert!(body.actor == STATIC && !body.dynamic());
            return idx;
        } else {
            self.keep_persistent(idx)
        };
        if body.dynamic() {
            self.moving.push(idx);
        }
        if body.actor == STATIC && !body.dynamic() {
            self.fixed.insert(&body, idx);
        } else {
            self.order.push(idx);
            self.actor_indices.push(idx);
        }
        idx
    }
    #[cfg(any(feature = "gameplay", test))]
    pub(crate) fn for_player(&mut self, eye: V3, clearance: f32) -> (&mut [Body], &[usize]) {
        self.nearby.clear();
        self.nearby.extend_from_slice(&self.actor_indices);
        self.fixed
            .visit(eye, clearance.max(1.5), |idx| self.nearby.push(idx));
        #[cfg(feature = "chaos_channels")]
        self.nearby.retain(|&id| {
            self.channels
                .allows(id, crate::runtime::chaos_channels::PAWN, true)
        });
        (&mut self.bodies, &self.nearby)
    }
    /// Find enabled candidates for a spherical area effect. This reports
    /// bounding box overlap. Call sphere_test for a narrow-phase contact.
    pub fn area_query(&self, center: V3, radius: f32, mut on_hit: impl FnMut(usize)) {
        if radius < 0. || !center.finite() || !radius.is_finite() {
            return;
        }
        let r2 = radius * radius;
        let mut inspect = |i| {
            let b: &Body = &self.bodies[i];
            if b.enabled && sphere_aabb(center, r2, b.p - b.extent, b.p + b.extent) {
                on_hit(i);
            }
        };
        for &idx in &self.actor_indices {
            inspect(idx);
        }
        self.fixed.visit(center, radius, inspect);
    }
    #[cfg(feature = "chaos_channels")]
    pub(crate) fn visit_fixed_candidates(&self, body: &Body, visit: impl FnMut(usize)) {
        self.fixed
            .visit(body.p, body.extent.x.max(body.extent.z), visit);
    }

    pub fn contact_count(&self) -> usize {
        self.contacts.len()
    }
    #[cfg(feature = "chaos")]
    pub(crate) fn exclude_joint_pair(&mut self, a: usize, b: usize, id: u32) {
        self.excluded_pairs
            .entry((a.min(b), a.max(b)))
            .or_default()
            .push(id);
    }

    // A joint may be broken, repaired or removed without changing the pair
    // table. Another intact joint can independently suppress the same pair.
    #[cfg(feature = "chaos")]
    pub(crate) fn excluded(&self, a: usize, b: usize) -> bool {
        self.excluded_pairs
            .get(&(a.min(b), a.max(b)))
            .is_some_and(|ids| {
                ids.iter()
                    .any(|&id| self.constraints.joints.get(id).is_some_and(|j| !j.broken()))
            })
    }

    #[cfg(feature = "chaos_channels")]
    pub(crate) fn overlap_geometry(&self, a: usize, b: usize) -> bool {
        let mut overlapping = false;
        contacts(&self.bodies[a], &self.bodies[b], |hit| {
            overlapping |= hit.depth >= 0.
        });
        overlapping
    }

    pub fn step(&mut self, ground: &Ground, gravity: f32) {
        self.contacts.clear();
        #[cfg(all(feature = "partition", feature = "gameplay"))]
        self.fixed.partition.invalid.clear();
        #[cfg(feature = "constraints")]
        self.constraints.wake(&mut self.bodies);
        for &idx in &self.moving {
            let b = &mut self.bodies[idx];
            if !b.enabled {
                continue;
            }
            #[cfg(feature = "partition")]
            if self.fixed.partition.quarantine(b) {
                continue;
            }
            if b.sleep >= 50 {
                continue;
            }
            let (linear, angular) = (0.9996, 0.995);
            #[cfg(feature = "chaos")]
            let (gravity, linear, angular) = match b.profile {
                Some(p) => (
                    gravity * p.gravity_scale,
                    p.linear_retention,
                    p.angular_retention,
                ),
                None => (gravity, linear, angular),
            };
            b.velocity.y -= gravity * STEP;
            b.velocity *= linear;
            b.spin *= angular;
            let r = match b.shape {
                Shape::Sphere(r) => r,
                #[cfg(feature = "chaos_capsules")]
                Shape::Capsule(r, _) => r,
                Shape::Box(h) => h.min_component(),
            };
            // Bound displacement to avoid stepping completely through thin geometry.
            let cap = (1.5 * r / STEP).clamp(4., 75.);
            if b.velocity.len2() > cap * cap {
                b.velocity = b.velocity.norm() * cap;
            }
            b.p += b.velocity * STEP;
            b.q.integrate(b.spin, STEP);
            b.bounds();
            #[cfg(feature = "partition")]
            if self.fixed.partition.quarantine(b) {
                continue;
            }
            #[cfg(feature = "chaos_channels")]
            if !self.channels.blocks(&self.bodies, idx, 0) {
                continue;
            }
            terrain_contacts(&self.bodies[idx], ground, |hit| {
                self.contacts.push(Contact::new(&self.bodies, idx, 0, hit))
            });
        }
        let bodies = &self.bodies;
        self.order.sort_by(|&i, &j| {
            let a = &bodies[i];
            let b = &bodies[j];
            (a.p.x - a.extent.x).total_cmp(&(b.p.x - b.extent.x))
        });
        for (k, &i) in self.order.iter().enumerate() {
            let a = &bodies[i];
            if !a.enabled {
                continue;
            }
            for &j in &self.order[k + 1..] {
                let b = &bodies[j];
                if b.p.x - b.extent.x > a.p.x + a.extent.x + SKIN {
                    break;
                }
                if !b.enabled || (!a.dynamic() && !b.dynamic()) {
                    continue;
                }
                if a.sleep >= 50 && (!b.dynamic() || b.sleep >= 50) && b.velocity.len2() < 1.0e-6 {
                    continue;
                }
                if b.sleep >= 50 && !a.dynamic() && a.velocity.len2() < 1.0e-6 {
                    continue;
                }
                let dist = (b.p - a.p).abs() - (a.extent + b.extent);
                if dist.y > SKIN || dist.z > SKIN {
                    continue;
                }
                #[cfg(feature = "chaos")]
                if self.excluded(i, j) {
                    continue;
                }
                #[cfg(feature = "chaos_channels")]
                if !self.channels.blocks(bodies, i, j) {
                    continue;
                }
                contacts(a, b, |hit| {
                    self.contacts.push(Contact::new(bodies, i, j, hit))
                });
            }
        }
        for &idx in &self.moving {
            let a = &bodies[idx];
            if !a.enabled || a.sleep >= 50 {
                continue;
            }
            self.fixed.visit(a.p, a.extent.x.max(a.extent.z), |j| {
                let b = &bodies[j];
                let dist = (b.p - a.p).abs() - (a.extent + b.extent);
                if b.enabled && dist.max_component() <= SKIN {
                    #[cfg(feature = "chaos_channels")]
                    if !self.channels.blocks(bodies, idx, j) {
                        return;
                    }
                    contacts(a, b, |hit| {
                        self.contacts.push(Contact::new(bodies, idx, j, hit))
                    });
                }
            });
        }
        self.strongest_impact = 0.;
        for c in &self.contacts {
            let a = &self.bodies[c.a];
            let b = &self.bodies[c.b];
            let vn = (a.point_speed(c.ra) - b.point_speed(c.rb)).dot(c.n);
            if -vn > self.strongest_impact {
                self.strongest_impact = -vn;
                self.impact_position = a.p + c.ra;
            }
        }
        #[cfg(feature = "constraints")]
        crate::constraints::prepare(self, ground, gravity);
        for _ in 0..10 {
            for c in &mut self.contacts {
                c.solve(&mut self.bodies);
            }
            #[cfg(feature = "constraints")]
            self.constraints.solve(&mut self.bodies);
        }
        for &idx in &self.moving {
            let b = &mut self.bodies[idx];
            if b.sleep >= 50 || !b.enabled {
                continue;
            }
            if b.velocity.len2() + b.spin.len2() < 0.0009 {
                b.sleep += 1;
                if b.sleep >= 50 {
                    b.velocity = ZERO;
                    b.spin = ZERO;
                }
            } else {
                b.sleep = 0;
            }
        }
        #[cfg(feature = "constraints")]
        crate::constraints::finish(self, ground, gravity);
        #[cfg(feature = "chaos_channels")]
        self.update_overlaps();
    }
}
impl Default for Physics {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::STAGE;
    #[test]
    fn spherical_area_query_observes_corners_and_disabled_objects() {
        assert!(!sphere_aabb(v(2., 2., 0.), 1., -ONE, ONE));
        assert!(sphere_aabb(v(2., 1., 0.), 1., -ONE, ONE));
        let mut p = Physics::new();
        let a = p.add(Body::new(
            STATIC,
            X * 8.,
            Quat::IDENTITY,
            Shape::Sphere(0.7),
            0.,
        ));
        let b = p.add(Body::new(1, X * 7., Quat::IDENTITY, Shape::Box(ONE), 12.));
        let c = p.add(Body::new(2, X * 7., Quat::IDENTITY, Shape::Box(ONE), 12.));
        p.bodies[c].enabled = false;
        let mut found = Vec::new();
        p.area_query(X * 6.5, 1., |i| found.push(i));
        found.sort_unstable();
        assert_eq!(found, [a, b]);
    }
    #[test]
    fn landscape_bins_include_edges_and_far_coordinates() {
        let ground = Ground::new(VOID, 0);
        for x in [-500., -8., 0., 8., 500.] {
            let mut world = Physics::new();
            let wall = Body::new(
                STATIC,
                v(x + 0.12, 2., 0.),
                Quat::IDENTITY,
                Shape::Box(v(0.2, 2., 1.)),
                0.,
            );
            let obstacle = world.add(wall);
            let mut ball = Body::new(
                1,
                v(x - 1., 2., 0.),
                Quat::IDENTITY,
                Shape::Sphere(0.25),
                1.,
            );
            ball.velocity = X * 6.;
            let id = world.add(ball);
            assert!(world.for_player(ball.p, 1.5).1.contains(&obstacle));
            for _ in 0..28 {
                world.step(&ground, 0.);
            }
            assert!(world.bodies[id].p.x < x && world.bodies[id].velocity.x < 0.);
        }
    }
    #[test]
    fn fast_overlap_agrees_with_closest_point_at_float_boundaries() {
        let mut rng = crate::noise::Rng(7941);
        for _ in 0..80000 {
            let p = rng.disc(350.) + Y * rng.range(-300., 300.);
            let extent = rng.disc(12.).abs() + Y * rng.range(0., 8.);
            let center = p + rng.disc(30.) + Y * rng.range(-10., 10.);
            let (lo, hi) = (p - extent, p + extent);
            let d = (center - center.max(lo).min(hi)).len2();
            assert!(sphere_aabb(center, d, lo, hi));
            if d > 0. {
                assert!(!sphere_aabb(
                    center,
                    f32::from_bits(d.to_bits() - 1),
                    lo,
                    hi
                ));
            }
            assert!(sphere_aabb(lo, 0., lo, hi));
            assert!(sphere_aabb(hi, 0., lo, hi));
        }
    }
    #[test]
    fn box_stack_on_flat_ground() {
        let g = Ground::new(STAGE, 0);
        let mut world = Physics::new();
        for j in 0..4 {
            world.add(Body::new(
                j,
                Y * (0.6 + j as f32 * 1.1),
                Quat::IDENTITY,
                Shape::Box(ONE * 0.5),
                1.,
            ));
        }
        for _ in 0..600 {
            world.step(&g, 12.);
        }
        for b in &world.bodies[1..] {
            assert!((b.p.y - (0.5 + b.actor as f32)).abs() < 0.065, "{b:?}");
            assert!(b.velocity.len() < 0.16, "{b:?}");
        }
    }
    #[test]
    fn glancing_impact_produces_rotation() {
        let g = Ground::new(VOID, 0);
        let mut world = Physics::new();
        let mut ball = Body::new(
            1,
            v(-1.5, 0.34, 0.),
            Quat::IDENTITY,
            Shape::Sphere(0.25),
            1.,
        );
        ball.velocity = X * 6.;
        world.add(ball);
        world.add(Body::new(
            2,
            ZERO,
            Quat::IDENTITY,
            Shape::Box(ONE * 0.5),
            1.,
        ));
        for _ in 0..36 {
            world.step(&g, 0.);
        }
        assert!(world.bodies[2].spin.z.abs() > 0.5);
        let momentum = world.bodies[1].velocity + world.bodies[2].velocity;
        assert!((momentum - X * (6. * 0.9996f32.powi(36))).len() < 1.0e-4);
    }
    #[test]
    fn sphere_contacts_rotated_box() {
        let q = Quat::euler(v(0., 0., 23.));
        let b = Body::new(0, ZERO, q, Shape::Box(v(2., 0.3, 1.)), 0.);
        let hit = sphere_test(q.rotate(Y * 0.7), 0.5, &b).unwrap();
        assert!((hit.depth - 0.1).abs() < 0.0001);
        assert!(hit.normal.dot(q.rotate(Y)) > 0.9999);
    }
}
