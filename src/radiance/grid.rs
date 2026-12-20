//! Conservative dominant-axis surface voxelization. Occupancy uses a padded
//! grid so a precomputed ray can stop at the border without testing three
//! coordinates per step. Only surface cells need material storage.
use super::*;
use crate::{
    mesh::BASE,
    scene::{DYNAMIC, HOVER, LIFT, NO_SHADOW, PATROL, PICKUP, PULSE, SPIN, TARGET},
    terrain::{BADLANDS, STAGE, VOID},
};
pub(super) const SX: usize = XN + 2;
pub(super) const SY: usize = SX * (ZN + 2);
const CELLS: usize = SY * (YN + 2);
pub(super) const BORDER: u16 = u16::MAX;
pub(super) const SOLID: u16 = BORDER - 1;
pub(super) const EMPTY: u16 = 0;
const _: () = assert!(CELLS <= u16::MAX as usize && XN * YN * ZN < SOLID as usize);
const DIMS: [i32; 3] = [XN as i32, YN as i32, ZN as i32];
const MAX_PATCHES: usize = 16384;

#[inline]
pub(super) const fn index(x: usize, y: usize, z: usize) -> usize {
    (x + 1) + (z + 1) * SX + (y + 1) * SY
}
#[inline]
pub(super) fn xyz(id: usize) -> [usize; 3] {
    [id % SX - 1, id / SY - 1, (id % SY) / SX - 1]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Finish {
    pub diffuse: V3,
    pub emission: V3,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub ptr: u16,
    pub normal: V3,
    pub color: Finish,
    pub casts: bool,
    weight: f32,
}
impl Cell {
    pub fn center(self) -> V3 {
        let [x, y, z] = xyz(self.ptr as usize);
        v(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5)
    }
}

#[derive(Default)]
pub(super) struct Grid {
    pub cells: Vec<u16>,
    pub faces: Vec<Cell>,
}
impl Grid {
    pub fn reset(&mut self) {
        self.cells.resize(CELLS, BORDER);
        for y in 0..YN {
            for z in 0..ZN {
                let p = index(0, y, z);
                self.cells[p..p + XN].fill(EMPTY);
            }
        }
        self.faces.clear();
    }
    pub fn copy_from(&mut self, other: &Self) {
        self.cells.clone_from(&other.cells);
        self.faces.clone_from(&other.faces);
    }
    fn put(&mut self, id: usize, normal: V3, color: Finish, casts: bool, weight: f32) {
        let slot = self.cells[id];
        if slot >= SOLID {
            return;
        }
        let data = Cell {
            ptr: id as u16,
            normal,
            color,
            casts,
            weight,
        };
        if slot == EMPTY {
            self.faces.push(data);
            self.cells[id] = self.faces.len() as u16;
        } else {
            let face = &mut self.faces[slot as usize - 1];
            if weight >= face.weight {
                *face = data;
            }
        }
    }

    fn raster_triangle(
        &mut self,
        points: [V3; 3],
        color: Finish,
        casts: bool,
        #[cfg(feature = "surfaces")] binding: Option<atlas::Binding<'_>>,
    ) {
        let [a, b, c] = points;
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        if hi.min_component() < 0. || lo.x > XN as f32 || lo.y > YN as f32 || lo.z > ZN as f32 {
            return;
        }
        let ab = b - a;
        let ac = c - a;
        let cross = ab.cross(ac);
        let area = cross.abs();
        let k = if area.x >= area.y && area.x >= area.z {
            0
        } else if area.y >= area.z {
            1
        } else {
            2
        };
        let projected = cross.array()[k];
        if !projected.is_finite() || projected.abs() < 1e-10 {
            return;
        }
        let normal = cross.norm();
        let (u, w) = ((k + 1) % 3, (k + 2) % 3);
        let first = lo.max(ZERO).array().map(|t| t.floor() as i32);
        let last = hi.array().map(|t| t.floor() as i32);
        let a = a.array();
        let e = ab.array();
        let f = ac.array();
        // Affine barycentric derivatives. Expanding each half space also
        // covers subcell railings and triangles that straddle a diagonal.
        let inv = projected.recip();
        let sx = f[w] * inv;
        let sy = -f[u] * inv;
        let tx = -e[w] * inv;
        let ty = e[u] * inv;
        let es = 0.46 * (sx.abs() + sy.abs()) + 0.0001;
        let et = 0.46 * (tx.abs() + ty.abs()) + 0.0001;
        let eh = 1.0001 + 0.46 * ((sx + tx).abs() + (sy + ty).abs());
        let bias = normal.array()[k] * 0.001;
        #[cfg(feature = "surfaces")]
        let mapped = binding.map(|b| b.project(sx, sy, tx, ty));
        // A broad moving area light covers a fractional strip at its edges.
        // Scale its power continuously inside each edge cell instead of
        // blinking on a complete additional row as the source translates.
        let broad = projected.abs() > 1.;
        let coverage =
            |k: usize, t: f32| (hi.array()[k].min(t + 1.) - lo.array()[k].max(t)).clamp(0., 1.);
        let mut cell = [0; 3];
        for y in first[w]..=last[w].min(DIMS[w] - 1) {
            let fy = y as f32 + 0.5 - a[w];
            cell[w] = y as usize;
            for x in first[u]..=last[u].min(DIMS[u] - 1) {
                let fx = x as f32 + 0.5 - a[u];
                let s = fx * sx + fy * sy;
                let t = fx * tx + fy * ty;
                if s < -es || t < -et || s + t > eh {
                    continue;
                }
                let depth = a[k] + s * e[k] + t * f[k] - bias;
                let z = depth.floor() as i32;
                if z < 0 || z >= DIMS[k] {
                    continue;
                }
                cell[u] = x as usize;
                cell[k] = z as usize;
                let id = index(cell[0], cell[1], cell[2]);
                #[cfg(feature = "surfaces")]
                let color = match &mapped {
                    Some(m) => match m.sample(s, t) {
                        Some(c) => c,
                        None => continue,
                    },
                    None => color,
                };
                let mut coat = color;
                let strength = 1. + color.emission.max_component().min(2.) * 3.;
                let weight = projected.abs().min(1.) * strength;
                if strength > 1. && broad {
                    coat.emission *= coverage(u, x as f32) * coverage(w, y as f32);
                }
                self.put(id, normal, coat, casts, weight);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Heights {
    basis: Basis,
    kind: Option<u32>,
    flat: bool,
    rows: Vec<f32>,
}
impl Heights {
    pub fn present(&self) -> bool {
        self.kind.is_some_and(|k| k != VOID)
    }
    pub fn sync(&mut self, ground: &Ground, basis: Basis) -> bool {
        if self.kind == Some(ground.kind) && self.basis == basis {
            return false;
        }
        self.basis = basis;
        self.kind = Some(ground.kind);
        self.flat = ground.is_flat();
        self.rows.clear();
        if self.present() && !self.flat {
            for z in 0..ZN + 2 {
                for x in 0..XN + 2 {
                    let p = basis.world(v(x as f32 - 0.5, 0., z as f32 - 0.5));
                    self.rows.push(ground.height(p.x, p.z));
                }
            }
        }
        true
    }
    pub fn raster(&self, grid: &mut Grid, basis: Basis) {
        if !self.present() || (!self.flat && basis != self.basis) {
            return;
        }
        let top = |height: f32| ((height - basis.origin.y) * basis.inv - 0.001).floor() as i32;
        let floor = top(0.);
        if self.flat && (floor < 0 || floor >= YN as i32) {
            return;
        }
        let albedo = match self.kind {
            Some(BADLANDS) => v(0.39, 0.17, 0.075),
            Some(STAGE) => v(0.139, 0.156, 0.176),
            _ => v(0.068, 0.109, 0.054),
        };
        for z in 0..ZN {
            for x in 0..XN {
                let (level, bottom, n) = if self.flat {
                    (floor, floor, Y)
                } else {
                    let i = x + 1 + (z + 1) * SX;
                    let level = top(self.rows[i]);
                    let [l, r, a, b] = [i - 1, i + 1, i - SX, i + SX].map(|j| self.rows[j]);
                    let slope = v(l - r, 2. / basis.inv, a - b).norm();
                    (level, level.min(top(l.min(r).min(a).min(b)) + 1), slope)
                };
                if level < 0 {
                    continue;
                }
                let bottom = bottom.clamp(0, YN as i32) as usize;
                for y in 0..bottom {
                    grid.cells[index(x, y, z)] = SOLID;
                }
                let color = Finish {
                    diffuse: albedo.lerp(v(0.155, 0.14, 0.126), 1. - n.y),
                    emission: ZERO,
                };
                for y in bottom..=(level as usize).min(YN - 1) {
                    grid.put(index(x, y, z), n, color, true, 0.5);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Item {
    kind: u32,
    transform: M4,
    mat: Surface,
    casts: bool,
}
impl Item {
    pub fn actor(
        a: &Actor,
        transform: Option<(V3, Quat)>,
        preview_time: Option<f32>,
    ) -> Option<(bool, Self)> {
        if matches!(a.kind, POINT | SPAWN | GRASS | FLOWERS | WIND) || a.kind >= CUSTOM + 256 {
            return None;
        }
        let (p, r) = transform.unwrap_or_else(|| (a.pos, Quat::euler(a.rot)));
        let moving = a.body == DYNAMIC
            || a.link != 0
            || matches!(
                a.action,
                SPIN | HOVER | PATROL | PICKUP | LIFT | PULSE | TARGET
            );
        let mut mat = a.mat;
        // Gameplay applies this to its own actor copy. The free-camera
        // viewer only supplies raw actors, mirroring render::local_lights.
        if a.action == PULSE {
            if let Some(time) = preview_time {
                mat.glow *= 1. + (a.speed * time + a.phase).sin() * a.amplitude.clamp(0., 1.);
            }
        }
        Some((
            moving,
            Self {
                kind: a.kind,
                transform: M4::trs(p, r, a.size),
                mat,
                casts: a.flags & NO_SHADOW == 0,
            },
        ))
    }
    pub fn scatter(a: &Scatter) -> Option<Self> {
        if !matches!(a.kind, BOULDER | SLAB | CLIFF | FIR) || a.size.max_component() < 0.64 {
            return None;
        }
        Some(Self {
            kind: a.kind,
            transform: M4::trs(a.pos, a.rot, a.size),
            mat: a.mat,
            casts: true,
        })
    }
}
#[derive(Default)]
pub(super) struct Geometry {
    shapes: Vec<Option<Proxy>>,
    #[cfg(feature = "surfaces")]
    pub maps: atlas::Maps,
}
impl Geometry {
    pub fn insert(&mut self, kind: u32, mesh: &Mesh) {
        let i = kind as usize;
        if self.shapes.len() <= i {
            self.shapes.resize_with(i + 1, || None);
        }
        self.shapes[i] = Some(Proxy::new(mesh));
    }
    pub fn clear_custom(&mut self) {
        self.shapes.truncate(CUSTOM as usize);
        #[cfg(feature = "surfaces")]
        {
            self.maps = atlas::Maps::default();
        }
    }
    fn ensure(&mut self, kind: u32) {
        if self.shapes.get(kind as usize).is_some_and(|s| s.is_some()) {
            return;
        }
        let mesh = match kind {
            FIR => {
                let mut m = Mesh::default();
                m.rod(ZERO, Y * 0.68, 0.037, 6, BASE);
                m.tube(
                    Y * 0.29,
                    Y * 0.94,
                    0.19,
                    0.01,
                    6,
                    true,
                    crate::mesh::Finish(v(0.19, 0.34, 0.16), 1.),
                );
                m
            }
            #[cfg(feature = "scans")]
            BOULDER | SLAB | CLIFF => {
                let i = ((kind - BOULDER) * 3 + 2) as usize;
                crate::mesh::formation_range(i..i + 1)
                    .pop()
                    .unwrap_or_default()
            }
            CUSTOM.. => return,
            _ => crate::prefabs::prop(kind, 2),
        };
        self.insert(kind, &mesh);
    }
    pub fn raster(&mut self, grid: &mut Grid, items: &[Item], basis: Basis) {
        let middle = v(XN as f32, YN as f32, ZN as f32) * 0.5;
        let center = basis.world(middle);
        let margins = middle / basis.inv;
        let mut budget = 120_000usize;
        #[cfg(feature = "surfaces")]
        if !self.maps.is_empty() {
            // Imported levels have large batches of shared static meshes.
            // Keep their UVs instead of replacing their later buildings
            // with opaque, white boxes. Fixed fields pay this cost once.
            budget = 512_000;
        }
        for item in items {
            let m = item.transform;
            // Do the common scatter rejection before even looking up a mesh.
            if item.kind < CUSTOM {
                let d = (m.column(3) - center).abs() - margins;
                let radius = m.column(0).len2() + m.column(1).len2() + m.column(2).len2();
                if d.max_component().max(0.).powi(2) > radius * 1.1 {
                    continue;
                }
            }
            self.ensure(item.kind);
            let Some(Some(proxy)) = self.shapes.get(item.kind as usize) else {
                continue;
            };
            let p = m.transform(proxy.center);
            let d = (p - center).abs();
            let e = m.column(0).abs() * proxy.extent.x
                + m.column(1).abs() * proxy.extent.y
                + m.column(2).abs() * proxy.extent.z;
            if (d - margins - e).max_component() > 0. {
                continue;
            }
            if e.max_component() * basis.inv < 0.15 && item.mat.glow <= 0. {
                continue;
            }
            if proxy.faces.len() > budget {
                // A draw-heavy scene still blocks rays after the triangle
                // budget. Use transformed model bounds as a coarse shell.
                let shell_pose = M4::trs(proxy.center, Quat::IDENTITY, proxy.extent * 2.);
                self.ensure(BOX);
                let Some(shell) = self.shapes[BOX as usize].as_ref() else {
                    continue;
                };
                let mut coarse = *item;
                coarse.transform = m * shell_pose;
                shell.raster(
                    grid,
                    &coarse,
                    basis,
                    #[cfg(feature = "surfaces")]
                    &self.maps,
                );
            } else {
                budget -= proxy.faces.len();
                proxy.raster(
                    grid,
                    item,
                    basis,
                    #[cfg(feature = "surfaces")]
                    &self.maps,
                );
            }
        }
    }
}
struct Patch {
    points: [[u16; 3]; 3],
    tint: [u8; 3],
    style: i8,
    #[cfg(feature = "surfaces")]
    coord: u16,
}
/// Quantized local positions let many instances share one proxy. Use a
/// coarser quantization only if the original would exceed the per-mesh cap.
struct Proxy {
    center: V3,
    extent: V3,
    faces: Vec<Patch>,
    #[cfg(feature = "surfaces")]
    uv: Vec<atlas::Coordinates>,
    stride: V3,
}
impl Proxy {
    fn new(mesh: &Mesh) -> Self {
        let (center, extent) = mesh.bounds();
        let triangles = mesh.indices.as_chunks::<3>().0;
        let mut faces = Vec::with_capacity(triangles.len().min(MAX_PATCHES));
        #[cfg(feature = "surfaces")]
        let mut uv = Vec::new();
        let lo = center - extent;
        let extent2 = extent * 2.;
        let mut levels = if triangles.len() <= MAX_PATCHES {
            32767
        } else {
            96
        };
        let stride = loop {
            let inv = levels as f32;
            let scale = extent2.max(ONE * 0.000001).recip() * inv;
            let convert = |p: V3| {
                ((p - lo) * scale)
                    .array()
                    .map(|t| t.round().clamp(0., inv) as u16)
            };
            faces.clear();
            #[cfg(feature = "surfaces")]
            uv.clear();
            for tri in triangles {
                let Some(a) = mesh.verts.get(tri[0] as usize) else {
                    continue;
                };
                let Some(b) = mesh.verts.get(tri[1] as usize) else {
                    continue;
                };
                let Some(c) = mesh.verts.get(tri[2] as usize) else {
                    continue;
                };
                let mut points = [convert(a.p), convert(b.p), convert(c.p)];
                if points[0] == points[1] || points[0] == points[2] || points[1] == points[2] {
                    continue;
                }
                let flip = (b.p - a.p).cross(c.p - a.p).dot(a.n + b.n + c.n) < 0.;
                if flip {
                    points.swap(1, 2);
                }
                #[cfg(feature = "surfaces")]
                let coord = if (32.0..1056.).contains(&a.style) {
                    let mut corners = [a.uv, b.uv, c.uv];
                    if flip {
                        corners.swap(1, 2);
                    }
                    let i = uv.len() as u16;
                    uv.push(atlas::Coordinates {
                        slot: a.style as u16 - 32,
                        uv: corners,
                    });
                    i
                } else {
                    u16::MAX
                };
                // On an imported material the tint field is a second UV
                // set and a signed tangent angle. Never use these as RGB.
                let tint = if a.style >= 32. {
                    [255; 3]
                } else {
                    ((a.tint + b.tint + c.tint) / 3.)
                        .array()
                        .map(|t| (t.clamp(0., 1.) * 255.).round() as u8)
                };
                faces.push(Patch {
                    points,
                    tint,
                    style: a.style.round() as i8,
                    #[cfg(feature = "surfaces")]
                    coord,
                });
                if faces.len() >= MAX_PATCHES {
                    break;
                }
            }
            if faces.len() < MAX_PATCHES || triangles.len() <= MAX_PATCHES || levels <= 6 {
                break extent2 / inv;
            }
            levels /= 2;
        };
        Self {
            center,
            extent,
            faces,
            #[cfg(feature = "surfaces")]
            uv,
            stride,
        }
    }
    fn raster(
        &self,
        grid: &mut Grid,
        item: &Item,
        basis: Basis,
        #[cfg(feature = "surfaces")] maps: &atlas::Maps,
    ) {
        let m = item.transform;
        let p = basis.grid(m.transform(self.center - self.extent));
        let x = m.column(0) * (basis.inv * self.stride.x);
        let y = m.column(1) * (basis.inv * self.stride.y);
        let z = m.column(2) * (basis.inv * self.stride.z);
        for face in &self.faces {
            let points = face
                .points
                .map(|[a, b, c]| p + x * (a as f32) + y * (b as f32) + z * (c as f32));
            let color = material(item.mat, face);
            grid.raster_triangle(
                points,
                color,
                item.casts,
                #[cfg(feature = "surfaces")]
                self.uv
                    .get(face.coord as usize)
                    .and_then(|uv| maps.binding(uv, item.mat.color)),
            );
        }
    }
}
fn material(mat: Surface, patch: &Patch) -> Finish {
    let [r, g, b] = patch.tint;
    let tint = v(r as f32, g as f32, b as f32) * (1. / 255.);
    if patch.style >= 32 {
        // A missing material table must not turn the entire imported
        // level into a full-white bounce source.
        return Finish {
            diffuse: mat.color.max(ZERO).min(ONE) * 0.18,
            emission: ZERO,
        };
    }
    let mut albedo = match patch.style {
        0 | 4 | 6 => mat.color * tint,
        _ => tint,
    };
    if patch.style == 0 && mat.texture >= 0 && cfg!(feature = "textures") {
        // Approximate whole-map color at probe scale. Do not retain source
        // textures in Wasm after WebGL has consumed them.
        let average = match mat.texture {
            0 => v(0.38, 0.37, 0.35),
            1 => v(0.32, 0.45, 0.25),
            2 => v(0.42, 0.39, 0.34),
            3 => v(0.47, 0.30, 0.19),
            4 => v(0.27, 0.35, 0.21),
            5 => v(0.57, 0.32, 0.20),
            _ => v(0.59, 0.46, 0.31),
        };
        albedo = albedo * average;
    }
    let srgb = albedo.max(ZERO).min(ONE);
    let linear = srgb * (srgb * (srgb * 0.305306 + ONE * 0.682171) + ONE * 0.012523);
    let metal = match patch.style {
        1 => 0.31,
        2 => 0.84,
        3..=5 => 0.,
        7 => 0.7,
        _ => mat.metal,
    };
    let glow = if matches!(patch.style, 0 | 3 | 4) {
        mat.glow.clamp(0., 8.)
    } else {
        0.
    };
    Finish {
        diffuse: linear * (1. - saturate(metal)),
        emission: linear * glow,
    }
}
