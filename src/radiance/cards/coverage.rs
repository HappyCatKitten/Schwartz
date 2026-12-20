//! Offline visibility from authored viewpoints. Keep the camera sampling
//! independent of the runtime's LOD selection and any screenshots.
use super::*;
use crate::{mesh::Vertex, scene::Camera};
use layers::{measure, Layer, Patch};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct CaptureView {
    pub camera: Camera,
    /// Depth-buffer resolution for projected importance, in samples.
    pub size: [usize; 2],
}

#[derive(Default, Debug, Clone, Copy)]
pub struct CoverageStats {
    pub objects: usize,
    /// Distinct object, material and signed axis combinations with samples.
    pub material_views: usize,
    pub multi_view_objects: usize,
    pub emissive_views: usize,
    pub visible_samples: usize,
    pub candidates: usize,
    pub thin: usize,
    pub emissive: usize,
    pub parallel: usize,
    pub projected: usize,
    pub improved: usize,
}

/// Bake the same SCCARDS2 format as cook_layered, using multiple source
/// views and material identity to distribute the existing second-card budget.
pub fn cook_coverage(
    level: &Level,
    maps: &[u8],
    config: Config,
    precise: bool,
    secondary: usize,
    views: &[CaptureView],
) -> Result<(Vec<u8>, CoverageStats), &'static str> {
    let mut capture = capture(level, maps, config, secondary, Some(Plan::new(views)?))?;
    let plan = capture.projection.take().unwrap();
    let (choices, count, stats) = plan.choose(&capture);
    Ok((capture.write(precise, choices, count), stats))
}

struct Projection {
    eye: V3,
    axes: [V3; 3],
    scale: f32,
    size: [usize; 2],
    z: Vec<Hit>,
}
#[derive(Clone, Copy, Default)]
struct Hit {
    p: V3,
    normal: V3,
    depth: f32,
    surface: u32,
    next: u32,
}

impl Projection {
    fn new(view: CaptureView) -> Self {
        let CaptureView {
            camera,
            size: [w, h],
        } = view;
        Self {
            eye: camera.pos,
            axes: camera.axes(),
            scale: h as f32 * 0.5 / (camera.fov.to_radians() * 0.5).tan(),
            size: [w, h],
            z: vec![Hit::default(); w * h],
        }
    }
    fn raster(
        &mut self,
        vertices: [Vertex; 3],
        id: u32,
        map: Option<&atlas::Projected<'_>>,
        face: V3,
    ) {
        // Clip the source triangle to the renderer's near plane before the
        // perspective divide, keeping source barycentrics in the vertices.
        const NEAR: f32 = 0.115;
        let [right, up, back] = self.axes;
        let [w, h] = self.size;
        let point = |p: V3| {
            let v = p - self.eye;
            crate::math::v(v.dot(right), -v.dot(up), -v.dot(back))
        };
        let pts = vertices.map(|v| point(v.p));
        if pts.iter().all(|p| p.z < NEAR) {
            return;
        }
        let mut clipped = [(ZERO, ZERO); 4];
        let mut n = 0;
        for i in 0..3 {
            let j = (i + 2) % 3;
            let (a, b) = (pts[j], pts[i]);
            let (s, t) = ([X, Y, Z][j], [X, Y, Z][i]);
            if (a.z < NEAR) != (b.z < NEAR) {
                let k = (NEAR - a.z) / (b.z - a.z);
                clipped[n] = (a.lerp(b, k), s.lerp(t, k));
                n += 1;
            }
            if b.z >= NEAR {
                clipped[n] = (b, t);
                n += 1;
            }
        }
        if n < 3 {
            return;
        }
        let project = |(v0, bary): (V3, V3)| {
            let z = 1. / v0.z;
            (
                v(
                    v0.x * self.scale * z + 0.5 * w as f32,
                    v0.y * self.scale * z + 0.5 * h as f32,
                    z,
                ),
                bary * z,
            )
        };
        let cross = |a: V3, b: V3| a.x * b.y - a.y * b.x;
        for i in 1..n - 1 {
            let [(a, d), (b, e), (c, f)] = [clipped[0], clipped[i], clipped[i + 1]].map(project);
            let area = cross(b - a, c - a);
            if !area.is_finite() || area.abs() < 1e-7 {
                continue;
            }
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            for y in lo.y as usize..(hi.y.ceil() as usize).min(h) {
                for x in lo.x as usize..(hi.x.ceil() as usize).min(w) {
                    let q = v(x as f32 + 0.5, y as f32 + 0.5, 0.) - a;
                    let s = cross(q, c - a) / area;
                    let t = cross(b - a, q) / area;
                    let r = 1. - s - t;
                    if r < 0. || s < 0. || t < 0. {
                        continue;
                    }
                    let z = 1. / (a.z * r + b.z * s + c.z * t);
                    let pixel = &mut self.z[x + w * y];
                    if !z.is_finite() || z <= 0. || pixel.depth > 0. && z >= pixel.depth {
                        continue;
                    }
                    let uvw = (d * r + e * s + f * t) * z;
                    let blend = |[a, b, c]: [V3; 3]| a * uvw.x + b * uvw.y + c * uvw.z;
                    let p = blend(vertices.map(|v| v.p));
                    let normal = blend(vertices.map(|v| v.n));
                    let normal = if normal.len2() > 1e-12 {
                        normal.norm()
                    } else {
                        face
                    };
                    if normal.dot(self.eye - p) <= 0.
                        || map.is_some_and(|m| m.sample(uvw.y, uvw.z).is_none())
                    {
                        continue;
                    }
                    *pixel = Hit {
                        p,
                        normal,
                        depth: z,
                        surface: id,
                        next: 0,
                    };
                }
            }
        }
    }
}

pub(super) struct Plan {
    projections: Vec<Projection>,
    objects: Vec<u8>,
    keys: BTreeMap<(u32, i32), u32>,
    // Per material-view masks, ordered -X,+X,-Y,+Y,-Z,+Z.
    masks: Vec<(u8, u8)>,
}
impl Plan {
    fn new(views: &[CaptureView]) -> Result<Self, &'static str> {
        let mut pixels = 0;
        if views.is_empty() || views.len() > 16 {
            return Err("Provide one to sixteen coverage cameras");
        }
        for &CaptureView {
            camera,
            size: [w, h],
        } in views
        {
            if !(1..=4096).contains(&w)
                || !(1..=4096).contains(&h)
                || !camera.encode().iter().all(|v| v.is_finite())
                || !(1.0..=160.).contains(&camera.fov)
                || camera.pos.abs().max_component() > 2.0e6
            {
                return Err("Invalid surface coverage camera");
            }
            pixels += w * h;
        }
        if pixels > 2_097_152 {
            return Err("Too many projected coverage samples");
        }
        Ok(Self {
            projections: views.iter().copied().map(Projection::new).collect(),
            objects: Vec::new(),
            keys: BTreeMap::new(),
            masks: Vec::new(),
        })
    }
    pub(super) fn begin_object(&mut self) {
        self.objects.push(0);
    }
    pub(super) fn project(
        &mut self,
        vertices: [Vertex; 3],
        style: f32,
        map: Option<&atlas::Projected<'_>>,
        face: V3,
    ) -> u32 {
        let object = self.objects.len() as u32;
        let id = *self.keys.entry((object, style as i32)).or_insert_with(|| {
            self.masks.push((0, 0));
            self.masks.len() as u32
        });
        for projection in &mut self.projections {
            projection.raster(vertices, id, map, face);
        }
        id
    }
    pub(super) fn mark(&mut self, id: u32, k: usize, normal: V3, emission: V3) {
        let bit = 1 << (k * 2 + usize::from(normal.array()[k] >= 0.));
        let mask = &mut self.masks[id as usize - 1];
        mask.0 |= bit;
        if emission.max_component() > 0. {
            mask.1 |= bit;
        }
        *self.objects.last_mut().unwrap() |= bit;
    }
    // Link visible source samples by occupied cell. IDs are local to the
    // cooker and never change the shipped card IDs or GPU ray seed.
    fn scatter(self, c: &Capture) -> (CoverageStats, Vec<u32>, Vec<Hit>) {
        let mut stats = CoverageStats {
            objects: self.objects.iter().filter(|&&m| m != 0).count(),
            multi_view_objects: self.objects.iter().filter(|m| m.count_ones() > 1).count(),
            material_views: self.masks.iter().map(|m| m.0.count_ones() as usize).sum(),
            emissive_views: self.masks.iter().map(|m| m.1.count_ones() as usize).sum(),
            ..Default::default()
        };
        let [nx, ny, nz] = c.config.dims;
        let origin = c.config.origin();
        let mut heads = vec![0; c.cells.len()];
        let mut hits = Vec::new();
        for projection in self.projections {
            for mut hit in projection.z {
                if hit.surface == 0 {
                    continue;
                }
                let p = (hit.p - origin) / c.config.pitch;
                if p.min_component() < 0. {
                    continue;
                }
                let [x, y, z] = p.array().map(|q| q as usize);
                if x >= nx || y >= ny || z >= nz {
                    continue;
                }
                let id = c.ids[x + nx * (z + nz * y)];
                if id == 0 {
                    continue;
                }
                let head = &mut heads[id as usize - 1];
                hit.next = *head;
                hit.p = p - v(x as f32, y as f32, z as f32);
                hits.push(hit);
                *head = hits.len() as u32;
            }
        }
        stats.visible_samples = hits.len();
        (stats, heads, hits)
    }
}

#[derive(Clone, Copy)]
struct Choice {
    index: usize,
    layer: Layer,
    priority: f32,
    thin: bool,
    emissive: bool,
    improved: usize,
}

fn match_score((axis, patch): &Patch, hit: Hit) -> f32 {
    let k = *axis;
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    let q = hit.p.array();
    let x = usize::from(q[a] >= 0.5);
    let y = usize::from(q[b] >= 0.5);
    let s = patch[x + 2 * y];
    if s.area <= 0. {
        return 0.;
    }
    let mut center = [0.; 3];
    center[k] = s.depth;
    center[a] = 0.25 + 0.5 * x as f32;
    center[b] = 0.25 + 0.5 * y as f32;
    let n = s.normal.norm();
    let alignment = saturate((n.dot(hit.normal) - 0.55) * 3.);
    let plane = saturate(1.25 - 4. * n.dot(V3::from(&center) - hit.p).abs());
    let identity = if hit.surface == s.surface { 1. } else { 0.65 };
    alignment * plane * identity * (0.6 + 0.4 * s.area.min(1.))
}
impl Plan {
    fn candidate(c: &Capture, index: usize, head: u32, hits: &[Hit]) -> Option<Choice> {
        let cell = c.cells[index];
        let primary = c.dominant(cell);
        let (axis, before) = primary;
        let (_, normal) = measure(&before);
        let mut best = None;
        let mut evaluate = |layer: Layer, weight: f32, thin: bool| {
            let (main, other) = c.projections(cell, Some(layer));
            let other = other.unwrap();
            let mut gain = 0.;
            let mut improved = 0;
            let mut next = head;
            while next > 0 {
                let hit = hits[next as usize - 1];
                next = hit.next;
                let before = match_score(&primary, hit);
                let after = match_score(&main, hit).max(match_score(&other, hit));
                gain += after - before;
                improved += usize::from(after > before + 0.1);
            }
            // Hidden parallel geometry cannot earn space solely by being
            // bright. The nearer opaque substrate has to continue blocking it.
            if matches!(layer, Layer::Parallel) && gain < 0.25 {
                return;
            }
            let luminosity = |patch: &Patch| {
                patch
                    .1
                    .iter()
                    .map(|s| s.material.emission.max_component().min(1.) * s.area.min(1.))
                    .sum::<f32>()
            };
            let glow = if matches!(layer, Layer::Reverse(_)) {
                luminosity(&main) + luminosity(&other)
            } else {
                luminosity(&other)
            };
            let emissive = glow > 0.;
            // Use marginal visible support. The square root leaves room
            // for indirect emitters and avoids a single close view winning
            // the entire budget. Thin luminous pairs protect both hemispheres.
            let priority = weight
                + 4. * gain.max(0.).sqrt()
                + glow.min(1.) * (if thin { 6. } else { 1. })
                + if thin { 0.45 } else { 0. };
            if weight <= 0.01 || priority <= 0.25 || gain < -0.5 {
                return;
            }
            if best
                .as_ref()
                .is_none_or(|old: &Choice| priority > old.priority)
            {
                best = Some(Choice {
                    index,
                    layer,
                    priority,
                    thin,
                    emissive,
                    improved,
                });
            }
        };
        for (k, &tile) in cell.iter().enumerate() {
            if tile == 0 {
                continue;
            }
            let tile = &c.tiles[tile as usize - 1];
            if k != axis {
                let (area, n) = measure(&tile.visible(k));
                evaluate(
                    Layer::Corner(k as u8),
                    area * ((1. - normal.dot(n)) * 2.).clamp(0., 1.),
                    false,
                );
                continue;
            }
            if let Some(alternate) = &tile.parallel {
                evaluate(Layer::Parallel, measure(alternate).0 * 0.25, false);
            }
            if let Some(sides) = &tile.sides {
                let left = sides[0].visible(k);
                let right = sides[1].visible(k);
                let (a, na) = measure(&left);
                let (b, nb) = measure(&right);
                let thin = left.iter().zip(&right).any(|(s, t)| {
                    s.area > 0.
                        && t.area > 0.
                        && s.normal.dot(t.normal) < -0.8
                        && (s.depth - t.depth).abs() <= 0.55
                });
                let reverse = na.dot(normal) >= nb.dot(normal);
                evaluate(
                    Layer::Reverse(reverse),
                    a.min(b) * (1. - na.dot(nb)).clamp(0., 1.),
                    thin,
                );
            }
        }
        best
    }
    fn choose(self, c: &Capture) -> (Vec<Option<Layer>>, usize, CoverageStats) {
        let (mut stats, heads, hits) = self.scatter(c);
        let limit = c.secondary_cards.min(MAX_CARDS - c.cells.len());
        let mut options = heads
            .into_iter()
            .enumerate()
            .filter_map(|(i, head)| Self::candidate(c, i, head, &hits))
            .collect::<Vec<_>>();
        stats.candidates = options.len();
        if options.len() > limit {
            options.select_nth_unstable_by(limit, |a, b| {
                b.priority
                    .total_cmp(&a.priority)
                    .then(a.index.cmp(&b.index))
            });
            options.truncate(limit);
        }
        let mut choices = vec![None; c.cells.len()];
        for item in &options {
            choices[item.index] = Some(item.layer);
            stats.thin += usize::from(item.thin);
            stats.emissive += usize::from(item.emissive);
            stats.parallel += usize::from(matches!(item.layer, Layer::Parallel));
            stats.projected += usize::from(item.improved > 0);
            stats.improved += item.improved;
        }
        (choices, options.len(), stats)
    }
}
