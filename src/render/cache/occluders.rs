//! Optional moving OBBs over a static capture. Only the small object table
//! changes. The world distance field and material planes stay immutable.
use super::{Engine, Lighting};
use crate::{
    gpu,
    math::{Quat, ONE, V3, ZERO},
    scene::{kind::BOX, Actor, GLASS, NO_SHADOW, PULSE},
};

pub(crate) const MAX: usize = 8;
type Bounds = (V3, V3);

/// One std140-compatible record. Position and half-extents are in world
/// metres. The quaternion maps object-space vectors into the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
struct Obstacle {
    center: [f32; 4], // w = emission
    half: [f32; 4],   // w = casts
    rotation: [f32; 4],
    base: [f32; 4], // linear RGB and diffuse weight
}

#[derive(Clone, Debug, Default, PartialEq)]
#[repr(C)]
struct Block {
    lo: [f32; 4], // w = number of visible occluders
    hi: [f32; 4], // w = number casting a shadow
    objects: [Obstacle; MAX],
}

const _: () = assert!(std::mem::size_of::<Block>() == 544);

fn eligible(a: &Actor) -> bool {
    a.kind == BOX && a.flags & GLASS == 0 && a.mat.texture == -1
}

fn union(into: &mut Option<Bounds>, (lo, hi): Bounds) {
    *into = Some(match *into {
        None => (lo, hi),
        Some((a, b)) => (a.min(lo), b.max(hi)),
    });
}

impl Obstacle {
    fn bounds(&self) -> Bounds {
        let q = Quat {
            xyz: V3::from(&self.rotation),
            w: self.rotation[3],
        };
        let [x, y, z] = q.axes();
        let size = x.abs() * self.half[0] + y.abs() * self.half[1] + z.abs() * self.half[2];
        let center = V3::from(&self.center);
        (center - size, center + size)
    }
    fn same_shadow(&self, b: &Self) -> bool {
        self.half == b.half && self.center[..3] == b.center[..3] && self.rotation == b.rotation
    }
}

impl Block {
    fn add(&mut self, a: &Actor, p: V3, q: Quat, pulse: f32) {
        let count = self.lo[3] as usize;
        let tint = a.mat.color.max(ZERO).min(ONE);
        // Same sRGB polynomial and metal partition as the card cooker.
        let linear = tint * (tint * (tint * 0.305306 + ONE * 0.682171) + ONE * 0.012523);
        let casts = if a.flags & NO_SHADOW == 0 { 1. } else { 0. };
        let item = Obstacle {
            center: p.with((a.mat.glow * pulse).clamp(0., 8.)),
            half: (a.size * 0.5).with(casts),
            rotation: q.xyz.with(q.w),
            base: linear.with(1. - a.mat.metal.clamp(0., 1.)),
        };
        let (mut lo, mut hi) = item.bounds();
        if count > 0 {
            lo = lo.min(V3::from(&self.lo));
            hi = hi.max(V3::from(&self.hi));
        }
        self.objects[count] = item;
        self.lo = lo.with((count + 1) as f32);
        self.hi = hi.with(self.hi[3] + casts);
    }

    /// Bound both shadow footprints. A material-only change affects a traced
    /// hit immediately, without invalidating the static direct-light atlas.
    fn footprints(&self, old: &Self, lighting: &Lighting, pitch: f32, change: &mut Option<Bounds>) {
        let mut swept = None;
        for (now, before) in self.objects.iter().zip(&old.objects) {
            if now.same_shadow(before) {
                continue;
            }
            for b in [now, before] {
                if b.half[3] > 0. {
                    union(&mut swept, b.bounds());
                }
            }
        }
        let Some((lo, hi)) = swept else {
            return;
        };
        // Shadow queries start 0.28 cells above a captured surface. Include
        // this shift and a small epsilon in both old and new footprints.
        let margin = ONE * (0.30 * pitch);
        let (lo, hi) = (lo - margin, hi + margin);
        if lighting.sun.direction[3] > 0. {
            let tail = V3::from(&lighting.sun.direction) * (-120. * pitch);
            union(change, (lo + tail.min(ZERO), hi + tail.max(ZERO)));
        }
        for lamp in &lighting.lamps[..lighting.count] {
            let p = V3::from(&lamp.pos_radius);
            let r = lamp.pos_radius[3];
            if (p - p.max(lo).min(hi)).len2() <= r * r {
                union(change, (p - ONE * r, p + ONE * r));
            }
        }
    }
}

#[derive(Default)]
pub(in crate::render) struct Occluders {
    ids: [u32; MAX],
    indices: [usize; MAX],
    current: Block,
    uploaded: Option<Block>,
}

impl Occluders {
    pub(in crate::render) fn sample(
        &mut self,
        actors: &[Actor],
        transforms: &[(V3, Quat)],
        hidden: &[bool],
        time: f32,
    ) {
        if self.ids[0] == 0 && self.current.lo[3] == 0. {
            return;
        }
        self.current = Block::default();
        for (&id, index) in self.ids.iter().zip(&mut self.indices) {
            if id == 0 {
                break;
            }
            // IDs remain stable across actor reordering, streaming and removal.
            if actors.get(*index).is_none_or(|a| a.id != id) {
                let Some(i) = actors.iter().position(|a| a.id == id) else {
                    continue;
                };
                *index = i;
            }
            let a = &actors[*index];
            if !eligible(a) || !a.is_visible() || hidden.get(*index) == Some(&true) {
                continue;
            }
            let (p, q) = transforms
                .get(*index)
                .copied()
                .unwrap_or_else(|| (a.pos, Quat::euler(a.rot)));
            let pulse = if transforms.is_empty() && a.action == PULSE {
                1. + (a.speed * time + a.phase).sin() * a.amplitude.clamp(0., 1.)
            } else {
                1.
            };
            self.current.add(a, p, q, pulse);
        }
    }

    #[cfg(feature = "radiosity")]
    pub(super) fn moved(&self) -> bool {
        self.uploaded.as_ref() != Some(&self.current)
    }

    // A black shutter can stop a recorded ray. A box that can return
    // energy needs the hit point and a fresh lighting query on each edit.
    #[cfg(feature = "transport_links")]
    pub(super) fn needs_hit_lighting(&self) -> bool {
        self.current
            .objects
            .iter()
            .any(|o| (o.base[3] > 0. || o.center[3] > 0.) && o.base[..3].iter().any(|&v| v > 0.))
    }

    pub(super) fn synchronize(
        &mut self,
        lighting: &Lighting,
        pitch: f32,
        mut change: Option<Bounds>,
        reset: bool,
    ) -> (Option<Bounds>, bool) {
        if self.uploaded.as_ref() == Some(&self.current) {
            return (change, reset);
        }
        if let Some(old) = &self.uploaded {
            self.current.footprints(old, lighting, pitch, &mut change);
        }
        // Block and its members are repr(C) arrays of f32, with no padding.
        // The destination is copied during this synchronous call.
        unsafe {
            gpu::card_boxes(
                (&self.current as *const Block).cast(),
                std::mem::size_of::<Block>(),
            );
        }
        self.uploaded = Some(self.current.clone());
        (change, true)
    }
}

impl Engine {
    /// Follow up to eight opaque, untextured box actors by ID in cache traces.
    /// Install the static capture first and leave these actors out of the bake.
    /// An empty slice clears the set. Failed edits leave it intact.
    pub fn set_surface_occluders(&mut self, ids: &[u32]) -> Result<(), &'static str> {
        if ids.len() > MAX || (!ids.is_empty() && self.renderer.cache.stats.cards == 0) {
            return Err("Supply up to eight actor IDs after installing a surface cache");
        }
        let mut selected = [0; MAX];
        let mut indices = [0; MAX];
        for (k, &id) in ids.iter().enumerate() {
            if id == 0 || selected[..k].contains(&id) {
                return Err("Expected unique actor IDs");
            }
            let i = self
                .scene
                .actors
                .iter()
                .position(|a| a.id == id && eligible(a))
                .ok_or("Expected an opaque box with a solid colour")?;
            selected[k] = id;
            indices[k] = i;
        }
        let table = &mut self.renderer.cache.occluders;
        table.ids = selected;
        table.indices = indices;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
