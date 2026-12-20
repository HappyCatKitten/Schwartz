//! Conservative dominant-axis capture. Clip each projected triangle to a
//! half-cell footprint, then split it at every crossed depth boundary.
use super::{atlas, scene, Capture, Sample, Tile};
use crate::{math::*, mesh::Vertex, scene::Surface};

// A triangle clipped against six half-spaces has at most nine corners.
// Keeping coordinates in f64 avoids cancellation on long thin triangles.
type Point = [f64; 3];
#[derive(Default)]
struct Polygon {
    points: [Point; 9],
    count: usize,
}

impl Polygon {
    fn push(&mut self, p: Point) {
        self.points[self.count] = p;
        self.count += 1;
    }

    fn bounds(&self, axis: usize) -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for p in &self.points[..self.count] {
            lo = lo.min(p[axis]);
            hi = hi.max(p[axis]);
        }
        (lo, hi)
    }

    fn clip(&self, axis: usize, edge: f64, upper: bool) -> Self {
        let mut out = Self::default();
        if self.count < 3 {
            return out;
        }
        let mut a = self.points[self.count - 1];
        for &b in &self.points[..self.count] {
            let da = a[axis] - edge;
            let db = b[axis] - edge;
            // Do not duplicate a vertex lying exactly on the clipping plane.
            if da * db < 0. {
                let t = da / (da - db);
                let mut p: Point = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
                p[axis] = edge;
                out.push(p);
            }
            if db == 0. || (db < 0.) == upper {
                out.push(b);
            }
            a = b;
        }
        out
    }

    fn slice(&self, axis: usize, start: f64, width: f64) -> Self {
        self.clip(axis, start, false)
            .clip(axis, start + width, true)
    }

    // Area in units of one projected texel, plus the 3D centre of area.
    fn measure(&self) -> Option<(f32, Point)> {
        if self.count < 3 {
            return None;
        }
        let a = self.points[0];
        let mut area = 0.;
        let mut center = [0.; 3];
        for pair in self.points[1..self.count].windows(2) {
            let (b, c) = (pair[0], pair[1]);
            let twice = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
            area += twice;
            for k in 0..3 {
                center[k] += twice * (a[k] + b[k] + c[k]);
            }
        }
        if area <= 1e-14 {
            return None;
        }
        Some(((2. * area) as f32, center.map(|n| n / (3. * area))))
    }
}

impl Sample {
    fn add(&mut self, candidate: Self, k: usize) {
        if self.area == 0. {
            *self = candidate;
            return;
        }
        let forward = self.normal.array()[k] >= 0.;
        let same_side = forward == (candidate.normal.array()[k] >= 0.);
        if same_side && (self.layer - candidate.layer).abs() < 1e-5 {
            // Sum adjacent coplanar fragments, including both halves of a
            // split quad. Avoid a diagonal seam in UV colour or coverage.
            self.area += candidate.area;
            let t = candidate.area / self.area;
            self.depth = mix(self.depth, candidate.depth, t);
            self.material.diffuse = self.material.diffuse.lerp(candidate.material.diffuse, t);
            self.material.emission = self.material.emission.lerp(candidate.material.emission, t);
            self.normal = self.normal.lerp(candidate.normal, t);
            self.centered |= candidate.centered;
            return;
        }
        // Depth-test from the exposed side of parallel layers. At an
        // intersection prefer the surface crossing the sample centre,
        // falling back to projected coverage for off-centre slivers.
        let replace = if self.centered != candidate.centered {
            candidate.centered
        } else if same_side && self.centered {
            (candidate.layer > self.layer) == forward
        } else {
            candidate.area.min(1.) > self.area.min(1.)
        };
        if replace {
            *self = candidate;
        }
    }
}

impl Tile {
    fn record(&mut self, sub: usize, k: usize, sample: Sample, split: bool) {
        if split {
            let side = usize::from(sample.normal.array()[k] >= 0.);
            if self.sides.is_none()
                && self
                    .samples
                    .iter()
                    .any(|s| s.area > 0. && usize::from(s.normal.array()[k] >= 0.) != side)
            {
                // All earlier samples share one side. Preserve the unsplit
                // path too, for cells that do not win a secondary slot.
                let sides = self.sides.get_or_insert_with(Default::default);
                sides[1 - side].samples = self.samples;
                sides[1 - side].lights = self.lights.clone();
            }
            if let Some(sides) = self.sides.as_mut() {
                sides[side].insert(sub, k, sample);
            }
        }
        let prior = self.samples[sub];
        self.insert(sub, k, sample);
        // Keep the rear patch of distinct parallel material surfaces. Never
        // split adjacent fragments of the same plane or opposed normals.
        if sample.surface != 0
            && prior.area > 0.
            && prior.surface != sample.surface
            && (prior.layer - sample.layer).abs() > 0.025
            && prior.normal.dot(sample.normal) > 0.90
        {
            let other = if self.samples[sub].surface == prior.surface {
                sample
            } else {
                prior
            };
            let pair = self.parallel.get_or_insert_with(Default::default);
            pair[sub].add(other, k);
        }
    }

    fn insert(&mut self, sub: usize, k: usize, sample: Sample) {
        self.samples[sub].add(sample, k);
        if sample.material.emission.max_component() > 0. {
            let lights = self.lights.get_or_insert_with(Default::default);
            let side = usize::from(sample.normal.array()[k] >= 0.);
            lights[sub][side].add(sample, k);
        }
    }

    pub(super) fn visible(&self, axis: usize) -> [Sample; 4] {
        let mut samples = self.samples;
        if let Some(lights) = &self.lights {
            for (s, pair) in samples.iter_mut().zip(lights.iter()) {
                let forward = s.normal.array()[axis] >= 0.;
                let glow = pair[usize::from(forward)];
                let offset = glow.layer - s.layer;
                if glow.area == 0. || (if forward { offset } else { -offset }) <= 1e-5 {
                    continue;
                }
                // A light in front of this side covers only its projected
                // fraction. Keep the hit plane and normal of the substrate.
                let cover = glow.area.min(1.);
                s.area = cover + (1. - cover) * s.area.min(1.);
                let t = cover / s.area;
                s.material.diffuse = s.material.diffuse.lerp(glow.material.diffuse, t);
                s.material.emission = s.material.emission.lerp(glow.material.emission, t);
            }
        }
        samples
    }
}

impl Capture {
    pub(super) fn triangle(
        &mut self,
        vertices: [Vertex; 3],
        mat: Surface,
        maps: &atlas::Maps,
    ) -> Result<(), &'static str> {
        let origin = self.config.origin().array();
        let dims = self.config.dims;
        let grid = vertices.map(|v| {
            let p = v.p.array();
            std::array::from_fn::<_, 3, _>(|i| {
                let x = (p[i] as f64 - origin[i] as f64) / self.config.pitch as f64;
                // Snap only numerical noise from axis-aligned rotations.
                if (x - x.round()).abs() < 1e-6 {
                    x.round()
                } else {
                    x
                }
            })
        });
        let [a, b, c] = grid;
        let mut cross = [0.; 3];
        for i in 0..3 {
            if a[i].max(b[i]).max(c[i]) < 0. || a[i].min(b[i]).min(c[i]) > dims[i] as f64 {
                return Ok(());
            }
            let (j, h) = ((i + 1) % 3, (i + 2) % 3);
            cross[i] = (b[j] - a[j]) * (c[h] - a[h]) - (b[h] - a[h]) * (c[j] - a[j]);
        }
        let mut k = 0;
        for i in 1..3 {
            if cross[i].abs() > cross[k].abs() {
                k = i;
            }
        }
        if cross[k].abs() < 1e-14 || !cross[k].is_finite() {
            return Ok(());
        }
        let (u, w) = ((k + 1) % 3, (k + 2) % 3);
        let mut poly = Polygon::default();
        for p in grid {
            poly.push([p[u], p[w], p[k]]);
        }
        let inv = 1. / cross[k];
        let sx = (c[w] - a[w]) * inv;
        let sy = (a[u] - c[u]) * inv;
        let tx = (a[w] - b[w]) * inv;
        let ty = (b[u] - a[u]) * inv;
        let bary = |x: f64, y: f64| {
            let (dx, dy) = (x - a[u], y - a[w]);
            (dx * sx + dy * sy, dx * tx + dy * ty)
        };
        let face = V3::from(&cross.map(|x| (x / cross[k].abs()) as f32)).norm();
        let style = vertices[0].style;
        let coords = atlas::Coordinates {
            slot: (style - 32.) as u16,
            uv: vertices.map(|v| v.uv),
        };
        let layer = if style >= 32. {
            let binding = maps
                .binding(&coords, mat.color)
                .ok_or("Missing imported material in radiance table")?;
            // One filtered sample covers half a cell in each projected direction.
            Some(binding.project(
                (sx * 0.5) as f32,
                (sy * 0.5) as f32,
                (tx * 0.5) as f32,
                (ty * 0.5) as f32,
            ))
        } else {
            None
        };
        let surface = if let Some(plan) = &mut self.projection {
            plan.project(vertices, style, layer.as_ref(), face)
        } else {
            0
        };
        let range = |poly: &Polygon, axis: usize, size: usize| {
            let (lo, hi) = poly.bounds(axis);
            (lo * 2.).floor() as usize..((hi * 2.).ceil() as usize).min(size * 2)
        };
        let mut xyz = [0; 3];
        for j in range(&poly, 1, dims[w]) {
            xyz[w] = j / 2;
            let row = poly.slice(1, j as f64 * 0.5, 0.5);
            for i in range(&row, 0, dims[u]) {
                xyz[u] = i / 2;
                let footprint = row.slice(0, i as f64 * 0.5, 0.5);
                if footprint.count < 3 {
                    continue;
                }
                let (lo, hi) = footprint.bounds(2);
                if hi < 0. || lo > dims[k] as f64 {
                    continue;
                }
                let (s0, t0) = bary(i as f64 * 0.5 + 0.25, j as f64 * 0.5 + 0.25);
                let center_depth = a[k] + (b[k] - a[k]) * s0 + (c[k] - a[k]) * t0;
                // For a plane exactly on a boundary choose its positive-side
                // cell once. Clamp at the volume's outermost face.
                let first = (lo.floor() as usize).min(dims[k] - 1);
                let end = (hi.ceil() as usize).clamp(first + 1, dims[k]);
                for h in first..end {
                    xyz[k] = h;
                    let slab = footprint.slice(2, h as f64, 1.);
                    let Some((area, p)) = slab.measure() else {
                        continue;
                    };
                    let depth = center_depth - h as f64;
                    let centered = s0 >= -1e-8
                        && t0 >= -1e-8
                        && s0 + t0 <= 1.00000001
                        && (-1e-8..=1.00000001).contains(&depth);
                    let ((s, t), z) = if centered {
                        ((s0, t0), depth)
                    } else {
                        (bary(p[0], p[1]), p[2] - h as f64)
                    };
                    let (s, t) = (s as f32, t as f32);
                    let blend = |[a, b, c]: [V3; 3]| a * (1. - s - t) + b * s + c * t;
                    let normal = blend(vertices.map(|v| v.n));
                    let normal = if normal.len2() > 1e-12 {
                        normal.norm()
                    } else {
                        face
                    };
                    let material = match &layer {
                        Some(layer) => match layer.sample(s, t) {
                            Some(f) => f,
                            None => continue,
                        },
                        None => {
                            scene::basic(mat, style as i32, blend(vertices.map(|v| v.tint)), normal)
                        }
                    };
                    if let Some(plan) = &mut self.projection {
                        plan.mark(surface, k, normal, material.emission);
                    }
                    let split = self.secondary_cards != 0;
                    self.tile(xyz, k)?.record(
                        i % 2 + 2 * (j % 2),
                        k,
                        Sample {
                            material,
                            surface,
                            normal,
                            area,
                            depth: z as f32,
                            layer: depth as f32,
                            centered,
                        },
                        split,
                    );
                }
            }
        }
        Ok(())
    }
}
