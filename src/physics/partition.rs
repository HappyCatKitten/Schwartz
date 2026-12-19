//! Resident scenery has short-lived body slots after all persistent bodies.
//! A sparse grid follows the stream in absolute world coordinates. Landscape
//! bins stay in place, including the special terrain anchor at index zero.
use super::*;
use crate::{
    colliders,
    scene::{FIXED, PARTITION_LIMIT, STILL},
};
use std::collections::HashMap;

/// Only changes to these fields require a new set of collision shapes.
#[derive(Clone, Copy, PartialEq)]
struct Source {
    kind: u32,
    shape: u32,
    pos: V3,
    rot: V3,
    size: V3,
    friction: f32,
    bounce: f32,
}

impl Source {
    fn new(a: &Actor) -> Option<Self> {
        // Stream records are validated by the codec. A Rust caller can also
        // supply a hand-built slice. Never attach a moving or invalid body.
        if a.body != FIXED
            || a.action != STILL
            || !a.is_visible()
            || matches!(a.kind, SPAWN | POINT)
            || !(a.kind <= BARREL || (CUSTOM..CUSTOM + 256).contains(&a.kind))
            || a.link != 0
            || a.shape > 2
            || !a.pos.finite()
            || !a.rot.finite()
            || a.rot.abs().max_component() > 36_000.
            || !a.size.finite()
            || a.pos.abs().max_component() > 1_000_000.
            || a.size.min_component() < 0.005
            || a.size.max_component() > 1000.
            || !(0.0..=2.).contains(&a.friction)
            || !(0.0..=1.).contains(&a.bounce)
        {
            return None;
        }
        Some(Self {
            kind: a.kind,
            shape: a.shape,
            pos: a.pos,
            rot: a.rot,
            size: a.size,
            friction: a.friction,
            bounce: a.bounce,
        })
    }
}

/// One centre per shape. Each occupied level uses cells at least as wide as
/// the widest shape assigned to it, so a long platform never expands the
/// search radius for an entire village of small props.
#[derive(Default)]
pub(super) struct Partition {
    pub(super) recording: bool,
    pub(super) mounted: bool,
    #[cfg(feature = "gameplay")]
    pub(super) invalid: Vec<usize>,
    sources: Vec<Source>,
    heads: HashMap<(i32, i32, u32), usize>,
    next: Vec<usize>,
    levels: u32,
    base: usize,
    first: usize,
}

impl Partition {
    /// Reject escaped or nonfinite moving bodies before querying terrain or
    /// building contacts. A disabled projectile can still reuse its handle.
    pub(super) fn quarantine(&mut self, b: &mut Body) -> bool {
        if !self.mounted
            || (b.p.finite()
                && b.p.abs().max_component() <= PARTITION_LIMIT
                && b.velocity.len2().is_finite()
                && b.spin.len2().is_finite()
                && b.q.xyz.finite()
                && b.q.w.is_finite()
                && b.extent.finite())
        {
            return false;
        }
        #[cfg(feature = "gameplay")]
        self.invalid.push(b.actor);
        b.enabled = false;
        b.p = ZERO;
        b.velocity = ZERO;
        b.spin = ZERO;
        b.q = Quat::IDENTITY;
        b.bounds();
        true
    }

    fn rebuild(&mut self, bodies: &[Body], base: usize) {
        self.base = base;
        self.first = 0;
        self.levels = 0;
        self.heads.clear();
        self.next.clear();
        self.next.reserve(bodies.len() - base);
        for b in &bodies[base..] {
            let mut size = 4.;
            let mut level = 0;
            while b.extent.x.max(b.extent.z) > size * 0.5 {
                size *= 2.;
                level += 1;
            }
            self.levels |= 1 << level;
            let cell = (
                (b.p.x / size).floor() as i32,
                (b.p.z / size).floor() as i32,
                level,
            );
            let prev = self.heads.insert(cell, self.next.len());
            self.next.push(prev.unwrap_or(usize::MAX));
        }
    }

    /// The logical order never changes when a persistent body is inserted.
    fn index(&self, local: usize) -> usize {
        self.base
            + if local < self.first {
                self.next.len() - self.first + local
            } else {
                local - self.first
            }
    }

    pub(super) fn visit(&self, p: V3, r: f32, mut emit: impl FnMut(usize)) {
        let mut levels = self.levels;
        if levels == 0 || p.x.abs().max(p.z.abs()) > PARTITION_LIMIT + r {
            return;
        }
        // Large area effects should cost at most a scan of all resident parts.
        let min_size = (4u32 << levels.trailing_zeros()) as f32;
        let width = 2. * r / min_size + 3.;
        if width * width * levels.count_ones() as f32 >= self.next.len() as f32 {
            for id in 0..self.next.len() {
                emit(self.index(id));
            }
            return;
        }
        while levels != 0 {
            let level = levels.trailing_zeros();
            levels &= levels - 1;
            let size = (4u32 << level) as f32;
            let d = (r + 0.5 * size + SKIN).next_up();
            // Outward rounding covers tangencies at large signed coordinates.
            let cells = |x: f32| {
                let lo = ((x - d).next_down() / size).floor() as i32;
                let hi = ((x + d).next_up() / size).floor() as i32;
                lo..=hi
            };
            for z in cells(p.z) {
                for x in cells(p.x) {
                    if let Some(&head) = self.heads.get(&(x, z, level)) {
                        let mut local = head;
                        while local != usize::MAX {
                            emit(self.index(local));
                            local = self.next[local];
                        }
                    }
                }
            }
        }
    }
}

fn same_surface(a: &Body, b: &Body) -> bool {
    a.p == b.p
        && a.q == b.q
        && a.shape == b.shape
        && a.enabled == b.enabled
        && a.friction == b.friction
        && a.restitution == b.restitution
}

fn close(a: &Body, b: &Body) -> bool {
    ((a.p - b.p).abs() - (a.extent + b.extent)).max_component() <= SKIN
}

impl Physics {
    /// Replace the static collision generated by the resident partition.
    /// Use the near detail slice, never the outer proxy view. Existing handles
    /// returned by [Self::add] are stable. Passing an empty slice unmounts it.
    pub fn set_partition(&mut self, actors: &[Actor]) {
        self.replace_partition(actors, None, !actors.is_empty());
    }

    /// Whether this world uses partition travel limits, including periods
    /// where no near cell has finished loading.
    pub fn partition_active(&self) -> bool {
        self.fixed.partition.mounted
    }

    #[cfg(feature = "gameplay")]
    pub(crate) fn invalid_partition_actors(&self) -> &[usize] {
        &self.fixed.partition.invalid
    }

    /// The transient subset of [Self::bodies]. Indices in this range are
    /// valid until the next partition replacement or call to [Self::add].
    pub fn partition_bodies(&self) -> std::ops::Range<usize> {
        let end = self.bodies.len();
        end - self.fixed.partition.next.len()..end
    }

    /// Rotate just one resident shape behind the new persistent body. No
    /// memmove, no rehash and no change to simulation or grid traversal order.
    pub(super) fn keep_persistent(&mut self, end: usize) -> usize {
        let grid = &mut self.fixed.partition;
        if grid.next.is_empty() {
            return end;
        }
        let idx = grid.base;
        self.bodies.swap(idx, end);
        grid.base += 1;
        grid.first += 1;
        if grid.first == grid.next.len() {
            grid.first = 0;
        }
        // The dynamic-vs-fixed pass always records the fixed body on side b.
        for contact in &mut self.contacts {
            if contact.b == idx {
                contact.b = end;
            }
        }
        idx
    }

    /// Remember the actual supporting surfaces of a sleeping object, since
    /// reloading a nearby cell may reorder every transient slot.
    fn supports(&self, i: usize, out: &mut Vec<Body>) {
        let a = &self.bodies[i];
        self.fixed
            .partition
            .visit(a.p, a.extent.x.max(a.extent.z), |j| {
                let b = &self.bodies[j];
                if b.enabled && close(a, b) {
                    out.push(*b);
                }
            });
    }

    pub(crate) fn replace_partition(
        &mut self,
        actors: &[Actor],
        support: Option<usize>,
        mounted: bool,
    ) -> Option<usize> {
        let unmount = self.partition_active() && !mounted;
        self.fixed.partition.mounted = mounted;
        if !unmount
            && self
                .fixed
                .partition
                .sources
                .iter()
                .copied()
                .eq(actors.iter().filter_map(Source::new))
        {
            return support;
        }
        let base = self.partition_bodies().start;
        let supported = support
            .filter(|&i| i >= base)
            .and_then(|i| self.bodies.get(i))
            .copied();
        let mut sleeping = Vec::new();
        for &i in &self.moving {
            let a = &self.bodies[i];
            if a.enabled && a.sleep != 0 {
                let mut before = Vec::new();
                self.supports(i, &mut before);
                sleeping.push((i, before));
            }
        }
        self.contacts.retain(|c| c.b < base);
        #[cfg(any(feature = "gameplay", test))]
        self.nearby.clear();
        self.bodies.truncate(base);
        let grid = &mut self.fixed.partition;
        grid.sources.clear();
        grid.recording = true;
        for a in actors {
            if let Some(source) = Source::new(a) {
                self.fixed.partition.sources.push(source);
                colliders::attach(self, STATIC, a);
            }
        }
        let grid = &mut self.fixed.partition;
        grid.recording = false;
        if unmount {
            // Evict the high-water allocation only when the world itself
            // leaves. Empty frames during asynchronous travel reuse storage.
            *grid = Partition::default();
            self.bodies.shrink_to(base + 32);
        } else {
            grid.rebuild(&self.bodies, base);
        }

        // A disappearing floor must wake its stack, even on a tick where
        // all those bodies would normally skip the solver. Leave remote
        // sleepers and all enabled, velocity and transform state untouched.
        let mut wake = Vec::new();
        let mut after = Vec::new();
        for (i, before) in sleeping {
            after.clear();
            self.supports(i, &mut after);
            if before.len() != after.len()
                || !before.iter().zip(&after).all(|(a, b)| same_surface(a, b))
            {
                self.bodies[i].sleep = 0;
                wake.push(i);
            }
        }
        while let Some(i) = wake.pop() {
            for &j in &self.moving {
                let b = &self.bodies[j];
                if b.enabled && b.sleep != 0 && close(&self.bodies[i], b) {
                    self.bodies[j].sleep = 0;
                    wake.push(j);
                }
            }
        }
        if let Some(old) = supported {
            let mut found = None;
            self.fixed.partition.visit(old.p, 0., |j| {
                if same_surface(&old, &self.bodies[j]) {
                    found = Some(j)
                }
            });
            found
        } else {
            support.filter(|&i| i < base)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{GHOST, HIDDEN, LIFT};
    fn sphere(id: usize, p: V3) -> Body {
        Body::new(id, p, Quat::IDENTITY, Shape::Sphere(0.5), 1.)
    }
    fn block(p: V3) -> Actor {
        Actor::new(BOX, p)
    }

    #[test]
    fn only_fixed_visible_shapes_use_the_regular_compound_proxies() {
        let mut world = Physics::new();
        let base = block(Y);
        let mut stairs = Actor::new(STAIR, v(1., 3., 5.));
        stairs.rot = v(10., -63., 3.);
        let gate = Actor::new(GATE, X * 10.);
        world.set_partition(&[
            Actor {
                body: DYNAMIC,
                ..base
            },
            Actor {
                body: GHOST,
                ..base
            },
            Actor {
                flags: HIDDEN,
                ..base
            },
            Actor {
                action: LIFT,
                ..base
            },
            Actor {
                pos: X * f32::NAN,
                ..base
            },
            Actor { size: ZERO, ..base },
            Actor {
                friction: -1.,
                ..base
            },
            Actor {
                kind: POINT,
                ..base
            },
            Actor {
                kind: SPAWN,
                ..base
            },
            stairs,
            gate,
        ]);
        assert_eq!(world.partition_bodies(), 1..39);
        assert!(
            world.moving.is_empty() && world.actor_indices.is_empty() && world.order.is_empty()
        );
        assert!(world.fixed.bins.is_empty());
        let mut reference = Physics::new();
        colliders::attach(&mut reference, STATIC, &stairs);
        colliders::attach(&mut reference, STATIC, &gate);
        assert_eq!(world.bodies, reference.bodies);
        world.set_partition(&[]);
        assert_eq!(world.bodies.len(), 1);
        assert!(world.fixed.partition.next.is_empty());
    }

    #[test]
    fn sparse_signed_cells_agree_with_brute_force_after_handle_rotation() {
        let mut world = Physics::new();
        let mut actors = Vec::new();
        for i in 0..2048 {
            let sign = if i % 2 == 0 { 1. } else { -1. };
            let x = sign * (990_000. + (i % 64) as f32 * 23.);
            let z = -sign * (801_280. + (i / 64) as f32 * 24.);
            let mut a = block(v(x, 2., z));
            a.rot = Y * (i % 130) as f32;
            a.size.x = [0.5, 1., 5., 12., 64., 244., 940.][i % 7];
            actors.push(a);
        }
        world.set_partition(&actors);
        for i in 0..19 {
            let id = world.add(sphere(i, X * i as f32));
            assert_eq!(id, i + 1);
        }
        let mut visited = 0;
        world
            .fixed
            .partition
            .visit(actors[147].pos, 1., |_| visited += 1);
        // Even with 940 m beams, one far-away query should reject at least 7/8 of the world.
        assert!(visited < actors.len() / 8, "visited {visited}");
        let check = |p: V3, r: f32| {
            let mut actual = vec![];
            world.area_query(p, r, |i| actual.push(i));
            actual.sort_unstable();
            let expected: Vec<_> = (1..world.bodies.len())
                .filter(|&i| {
                    let b = &world.bodies[i];
                    sphere_aabb(p, r * r, b.p - b.extent, b.p + b.extent)
                })
                .collect();
            assert_eq!(actual, expected, "at {p:?}, r={r}");
        };
        for a in actors.iter().step_by(7) {
            check(a.pos, 0.);
            check(a.pos + X * 1.25, 1.);
            check(a.pos + Z * 64., 49.);
        }
        check(ZERO, f32::MAX);
        check(X * 4.0e9, 0.);
    }

    #[test]
    fn cached_contacts_and_persistent_indices_survive_streaming() {
        let mut world = Physics::new();
        let terrain = Ground::new(VOID, 0);
        let origin = X * 4.;
        let first = world.add(Body::from_actor(STATIC, &block(origin)));
        let ball_a = world.add(sphere(0, origin + Y));
        let ball_b = world.add(sphere(1, Y));
        let mut surface = block(ZERO);
        world.set_partition(&[surface]);
        world.step(&terrain, 10.);
        assert_eq!(world.contact_count(), 2);
        let before = world.bodies[..4].to_vec();
        let impulse = world
            .contacts
            .iter()
            .map(|c| c.normal_sum)
            .collect::<Vec<_>>();
        let extra = world.add(Body::from_actor(STATIC, &block(-origin)));
        let third = world.add(sphere(2, -origin + Y));
        assert_eq!((first, ball_a, ball_b, extra, third), (1, 2, 3, 4, 5));
        assert_eq!(world.partition_bodies(), 6..7);
        assert!(world.contacts.iter().any(|c| c.a == ball_b && c.b == 6));
        surface.mat.glow = 4.;
        world.set_partition(&[surface]); // shading alone has no effect on contacts
        assert_eq!(
            impulse,
            world
                .contacts
                .iter()
                .map(|c| c.normal_sum)
                .collect::<Vec<_>>()
        );
        assert_eq!(before, world.bodies[..4]);
        world.set_partition(&[]);
        assert_eq!(world.contact_count(), 1);
        assert_eq!((world.contacts[0].a, world.contacts[0].b), (ball_a, first));
        assert_eq!(world.bodies.len(), 6);
        assert_eq!(world.moving, [2, 3, 5]);
        assert_eq!(world.actor_indices, [2, 3, 5]);
        world.step(&terrain, 10.);
        assert!(world.contacts.iter().any(|c| c.a == third && c.b == extra));
        assert!(!world.contacts.iter().any(|c| c.a == ball_b));
    }

    #[test]
    fn removing_or_adding_support_wakes_just_the_affected_stack() {
        let mut world = Physics::new();
        let left = block(ZERO);
        let right = block(X * 10.);
        let mut asleep = |i, p| {
            let mut b = sphere(i, p);
            b.sleep = 50;
            world.add(b)
        };
        let bottom = asleep(0, Y);
        let top = asleep(1, Y * 2.);
        let remote = asleep(2, right.pos + Y);
        world.set_partition(&[left, right]);
        assert_eq!(world.bodies[bottom].sleep, 0);
        for b in &mut world.bodies[1..4] {
            b.sleep = 50;
        }
        world.set_partition(&[right, left]);
        assert!(world.bodies[1..4].iter().all(|b| b.sleep == 50));
        world.set_partition(&[right]);
        assert_eq!(world.bodies[bottom].sleep, 0);
        assert_eq!(world.bodies[top].sleep, 0);
        assert_eq!(world.bodies[remote].sleep, 50);
        world.step(&Ground::new(VOID, 0), 9.81);
        assert!(world.bodies[top].p.y < 2.);
        assert_eq!(world.bodies[remote].p, right.pos + Y);
    }
}
