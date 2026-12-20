//! Optional WebGPU direct-light grid. A sparse tile contains source
//! indices, a dense one contains as many 32-bit masks as the scene needs.
//! Neither representation can discard a neighbour when the camera moves.
use super::*;
use std::collections::BTreeMap;

const CELLS: usize = 2 * 16 * 8;
const HEADER: usize = 3;
const BASE: usize = HEADER + CELLS;
const STRIDE: usize = if cfg!(feature = "rect_lights") { 7 } else { 5 };
const SPARSE: u32 = 32;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "gpu")]
extern "C" {
    fn light_grid(ptr: *const u8, bytes: usize);
}

pub(crate) struct Emitter {
    pub(crate) actor: u32,
    /// Zero for ordinary scene actors. Partition cells use their ID plus one.
    pub(crate) scope: u32,
    pub(crate) axis: V3,
    pub(crate) light: Light,
}

struct Profile {
    edge: f32,
    samples: Vec<f32>,
}

#[derive(Default)]
pub(crate) struct Grid {
    pub(crate) enabled: bool,
    pub(crate) sources: Vec<Emitter>,
    pub(crate) ranked: [usize; MAX_LIGHTS],
    profiles: BTreeMap<(u32, u32), Profile>,
    bounds: Vec<[[u8; 4]; 2]>,
    words: Vec<[u32; 4]>,
}

fn each_tile(rects: [[u8; 4]; 2], mut visit: impl FnMut(usize)) {
    for (view, [left, right, bottom, top]) in rects.into_iter().enumerate() {
        for y in bottom..top {
            for x in left..right {
                visit(view * 128 + (y * 16 + x) as usize);
            }
        }
    }
}

impl Grid {
    pub(crate) fn begin(&mut self) {
        self.sources.clear();
        self.ranked.fill(usize::MAX);
    }

    pub(crate) fn push(&mut self, actor: u32, scope: u32, axis: V3, light: Light) -> usize {
        let index = self.sources.len();
        self.sources.push(Emitter {
            actor,
            scope,
            axis,
            light,
        });
        index
    }

    #[cfg(feature = "rect_lights")]
    pub(crate) fn configure_panels(&mut self, enabled: bool, shadows: bool) {
        for source in &mut self.sources {
            let light = &mut source.light;
            if light.cone[3] < 0. {
                if !enabled {
                    light.cone[3] = 85_f32.to_radians().cos();
                    light.rect_u = [0.; 4];
                    light.rect_v = [0.; 4];
                } else if !shadows {
                    light.rect_u[3] = 0.;
                }
            }
        }
    }

    /// The panel atlas operates on the legacy ranked set. Copy back the
    /// resolved physical tile by exact source index, never just actor ID.
    pub(crate) fn sync_ranked(&mut self, frame: &Frame) {
        if self.enabled {
            for (slot, &i) in self.ranked.iter().enumerate() {
                if let Some(source) = self.sources.get_mut(i) {
                    source.light = frame.lights[slot];
                }
            }
        }
    }

    pub(crate) fn clear_profiles(&mut self) {
        self.profiles.clear();
    }

    // Uniform vertical angles, 0 to 180 degrees around local -Z. Preserve
    // peak intensity on the actor and store relative candela in the profile.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn profile(&mut self, actor: u32, scope: u32, edge: f32, values: &[f32]) -> bool {
        if !(1..=60000).contains(&actor)
            || !(0.25..=8.).contains(&edge)
            || (!values.is_empty() && !(2..=181).contains(&values.len()))
            || values.iter().any(|&v| !v.is_finite() || v < 0.)
        {
            return false;
        }
        let key = (scope, actor);
        if values.is_empty() && edge == 2. {
            self.profiles.remove(&key);
            return true;
        }
        let peak = values.iter().copied().fold(0., f32::max);
        if (!values.is_empty() && peak <= 0.)
            || (self.profiles.len() >= 4096 && !self.profiles.contains_key(&key))
        {
            return false;
        }
        self.profiles.insert(
            key,
            Profile {
                edge,
                samples: values.iter().map(|value| value / peak).collect(),
            },
        );
        true
    }

    fn pack(&mut self, frame: &Frame) {
        let n = self.sources.len();
        let data = &mut self.words;
        data.clear();
        data.resize(BASE + STRIDE * n, [0; 4]);
        data[0] = [1, n as u32, STRIDE as u32, BASE as u32];
        self.bounds.clear();
        let columns = partitions::<17>(frame.clip, 0);
        let rows = partitions::<9>(frame.clip, 1);
        let planes = Frustum::new(frame.clip);
        let mut counts = [0u32; CELLS];
        for (i, source) in self.sources.iter().enumerate() {
            let l = source.light;
            let mut p = V3::from(&l.pos_radius);
            let r = l.pos_radius[3] + 0.002;
            let mut rects = [[0; 4]; 2];
            let views = 1 + usize::from(frame.lake[3] > 0.5);
            for (view, rect) in rects.iter_mut().take(views).enumerate() {
                if view == 1 {
                    p.y = 2. * frame.lake[0] - p.y;
                }
                if !planes.visible(p, r) {
                    continue;
                }
                let x = span(&columns, p, r);
                let y = span(&rows, p, r);
                *rect = [x.start as u8, x.end as u8, y.start as u8, y.end as u8];
            }
            each_tile(rects, |cell| counts[cell] += 1);
            self.bounds.push(rects);
            let start = BASE + STRIDE * i;
            data[start] = l.pos_radius.map(f32::to_bits);
            data[start + 1] = l.power.map(f32::to_bits);
            data[start + 2] = l.cone.map(f32::to_bits);
            let mut metadata = [source.actor, source.scope, 0, 0];
            let mut edge = 2.;
            if let Some(profile) = self.profiles.get(&(source.scope, source.actor)) {
                edge = profile.edge;
                metadata[2] = (4 * data.len()) as u32;
                metadata[3] = profile.samples.len() as u32;
                data[2][0] += 1;
                data[2][1] += metadata[3];
                for chunk in profile.samples.chunks(4) {
                    let mut row = [0; 4];
                    for (dst, f) in row.iter_mut().zip(chunk) {
                        *dst = f.to_bits();
                    }
                    data.push(row);
                }
            }
            data[start + 3] = metadata;
            data[start + 4] = source.axis.with(edge).map(f32::to_bits);
            #[cfg(feature = "rect_lights")]
            {
                data[start + 5] = l.rect_u.map(f32::to_bits);
                data[start + 6] = l.rect_v.map(f32::to_bits);
            }
        }
        // Descriptors store a word offset, source count and optional mask
        // width. The final partial mask and alignment padding stay zeroed.
        let mut at = 4 * data.len();
        let mut heads = [0usize; CELLS];
        for (cell, &count) in counts.iter().enumerate() {
            // With a large streamed world, 33 local sources may occupy
            // only a tiny fraction of the table. Do not scan thousands of
            // empty mask words to reach the final one.
            let words = n.div_ceil(32);
            let masks = if count > SPARSE && words < count as usize {
                words
            } else {
                0
            };
            heads[cell] = at;
            data[HEADER + cell] = [at as u32, count, masks as u32, 0];
            let size = if masks > 0 { masks } else { count as usize };
            data[1][0] += count;
            data[1][1] = data[1][1].max(count);
            data[1][2] += u32::from(count > SPARSE);
            data[1][3] += size as u32;
            at += size;
        }
        data.resize(at.div_ceil(4), [0; 4]);
        for (i, &rects) in self.bounds.iter().enumerate() {
            each_tile(rects, |cell| {
                let head = &mut heads[cell];
                if data[HEADER + cell][2] != 0 {
                    let offset = *head + i / 32;
                    data[offset / 4][offset % 4] |= 1 << (i % 32);
                } else {
                    data[*head / 4][*head % 4] = i as u32;
                    *head += 1;
                }
            });
        }
    }

    pub(crate) fn upload(&mut self, frame: &Frame) {
        if self.enabled {
            self.pack(frame);
        } else {
            self.words.clear();
        }
        #[cfg(target_arch = "wasm32")]
        // SAFETY: The import consumes the complete initialized u32 span
        // synchronously and never retains a pointer across Wasm growth.
        unsafe {
            light_grid(self.words.as_ptr().cast(), self.words.len() * 16);
        }
    }
}

#[cfg(test)]
mod tests;
