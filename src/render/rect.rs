//! A camera-independent local shadow atlas for one-sided rectangular emitters.
//! A tile belongs to the source, not its position in the view-dependent heap.
use super::*;
use crate::scene::{MAX_LIGHTS, NO_SHADOW};

pub(super) const ATLAS: u32 = 43;
const CAPACITY: usize = 16;
const TILE: [u32; 4] = [128, 256, 384, 512];
const NEAR: f32 = 0.0125;

#[cfg(test)]
mod tests;

pub(super) fn set_panel(light: &mut Light, actor: &Actor, rotation: Quat) {
    light.cone = rotation.rotate(-Z).with(-1.);
    let shadow = if actor.flags & NO_SHADOW == 0 {
        -1.
    } else {
        0.
    };
    light.rect_u = (rotation.rotate(X) * (actor.size.x.max(0.005) * 0.5)).with(shadow);
    light.rect_v = (rotation.rotate(Y) * (actor.size.y.max(0.005) * 0.5)).with(actor.id as f32);
}

// These equations are also used in mesh.vert and rect_lights.glsl.
// Perspective reaches 76 degrees on each side of the emitter's normal.
fn projection(light: &Light) -> M4 {
    let center = V3::from(&light.pos_radius);
    let right = V3::from(&light.rect_u).norm();
    let up = V3::from(&light.rect_v).norm();
    let forward = V3::from(&light.cone);
    let view = M4::view(center, right, up, -forward);
    M4::perspective(2. * 4_f32.atan(), 1., NEAR, light.pos_radius[3], [0.; 2]).0 * view
}

#[derive(Clone, Copy, Default)]
struct Entry {
    id: u32,
    clip: Option<M4>,
    moving: bool,
    updated: u32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub lights: u32,
    pub resident: u32,
    pub refreshed: u32,
    pub tile_size: u32,
}

pub struct Atlas {
    pub enabled: bool,
    pub shadows: bool,
    pub stats: Stats,
    slots: [Entry; CAPACITY],
    size: u32,
}
impl Default for Atlas {
    fn default() -> Self {
        Self {
            enabled: true,
            shadows: true,
            stats: Stats::default(),
            slots: [Entry::default(); CAPACITY],
            size: 0,
        }
    }
}

impl Atlas {
    /// Switch the same lights to a wide cone to help inspect the difference.
    pub(super) fn configure(&self, frame: &mut Frame) {
        for light in &mut frame.lights[..frame.options[2] as usize] {
            if light.cone[3] >= 0. {
                continue;
            }
            if !self.enabled {
                light.cone[3] = 85_f32.to_radians().cos();
                light.rect_u = [0.; 4];
                light.rect_v = [0.; 4];
            } else if !self.shadows {
                light.rect_u[3] = 0.;
            }
        }
    }

    pub(super) fn prepare(
        &mut self,
        visibility: &mut Visibility,
        frame: &mut Frame,
        index: u32,
        invalidate: bool,
    ) -> Vec<([f32; 4], List)> {
        self.stats = Stats::default();
        let mut candidates = [(0usize, 0f32); MAX_LIGHTS];
        let mut count = 0;
        let eye = V3::from(&frame.eye);
        for (i, l) in frame.lights[..frame.options[2] as usize]
            .iter_mut()
            .enumerate()
        {
            if l.cone[3] >= 0. {
                continue;
            }
            self.stats.lights += 1;
            if l.rect_u[3] >= 0. {
                continue;
            }
            // A full atlas degrades the least influential lights to unshadowed.
            l.rect_u[3] = 0.;
            let r2 = l.pos_radius[3].powi(2);
            let d2 = (V3::from(&l.pos_radius) - eye).len2();
            let score = V3::from(&l.power).max_component() * r2 / (0.1 + r2 + d2);
            candidates[count] = (i, score);
            count += 1;
        }
        let q = frame.options[0] as usize;
        let tile = TILE[q];
        // An inactive sampler still needs a complete depth texture on WebGL.
        let size = if count == 0 { 1 } else { 4 * tile };
        if self.size != size {
            gpu::target(ATLAS, size, size, gpu::LOCAL_DEPTH);
            self.size = size;
            self.slots.fill(Entry::default());
        }
        if invalidate {
            self.slots.fill(Entry::default());
        }
        if count == 0 {
            return Vec::new();
        }
        self.stats.tile_size = tile;
        candidates[..count].sort_unstable_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| frame.lights[a.0].rect_v[3].total_cmp(&frame.lights[b.0].rect_v[3]))
        });
        let count = count.min(CAPACITY);
        self.stats.resident = count as u32;

        // Reserve all existing assignments first. Warm emitters don't move
        // when a newly visible light outranks them or the camera turns.
        let mut used = 0u32;
        let mut slots = [None; CAPACITY];
        for (to, &(i, _)) in slots.iter_mut().zip(&candidates[..count]) {
            let id = frame.lights[i].rect_v[3] as u32;
            if let Some(slot) = self.slots.iter().enumerate().position(|(j, entry)| {
                used & (1 << j) == 0 && entry.id == id && entry.clip.is_some()
            }) {
                used |= 1 << slot;
                *to = Some(slot);
            }
        }
        let mut jobs = Vec::new();
        for (old, &(i, _)) in slots.into_iter().zip(&candidates[..count]) {
            let slot = old.unwrap_or_else(|| used.trailing_ones() as usize);
            used |= 1 << slot;
            let l = &mut frame.lights[i];
            l.rect_u[3] = (slot + 1) as f32;
            let entry = &mut self.slots[slot];
            let clip = projection(l);
            let moving = visibility.moving_in(clip);
            let wind = cfg!(any(feature = "flora", feature = "instancing"))
                && frame.sky[2] > 0.
                && index.wrapping_sub(entry.updated) >= [18, 13, 9, 5][q];
            if old.is_some() && entry.clip == Some(clip) && !entry.moving && !moving && !wind {
                continue;
            }
            *entry = Entry {
                id: l.rect_v[3] as u32,
                clip: Some(clip),
                moving,
                updated: index,
            };
            let origin = V3::from(&l.pos_radius);
            let mut list = visibility.collect(clip, View::SunNear, origin, q as u32);
            if moving {
                let dynamic = visibility.collect(clip, View::MovingShadow, origin, q as u32);
                list.triangles += dynamic.triangles;
                list.calls.extend(dynamic.calls);
            }
            // Even an empty list must clear a tile previously occupied by a caster.
            jobs.push(([i as f32, slot as f32, tile as f32, -2.], list));
        }
        self.stats.refreshed = jobs.len() as u32;
        jobs
    }
}
