//! Estimate visible UV rectangles on the CPU. Clip in homogeneous space
//! before taking derivatives to avoid requesting the whole wall up close.
use crate::{
    engine::Engine,
    gpu::{self, Frame, Instance},
    math::{M4, V3},
    mesh::Mesh,
    scene::finish,
    texture_stream::{Asset, Budget, Cache, Demand, STRIDE},
    visibility::{List, Visibility},
};

#[derive(Default)]
pub(super) struct State {
    cache: Option<Cache>,
    allocated: [u32; 3],
    #[cfg(feature = "material_tiles")]
    compressed: bool,
    #[cfg(feature = "material_tiles")]
    decoded: Vec<u8>,
    demand: Vec<Demand>,
}
impl Engine {
    /// Replace the streamed colour or material archive. Slot zero is ready
    /// immediately. A failure leaves the previous texture and tickets live.
    pub fn mount_texture(&mut self, asset: Asset, budget: Budget) -> Result<u32, String> {
        let cache = Cache::with_budget(asset, budget)?;
        #[cfg(feature = "stream_budget")]
        self.check_texture_mount(&cache)?;
        let generation = cache.generation();
        self.renderer.tiles.cache = Some(cache);
        #[cfg(feature = "stream_budget")]
        self.resize_streams();
        self.renderer.invalidate();
        Ok(generation)
    }
    pub fn texture(&self) -> Option<&Cache> {
        self.renderer.tiles.cache.as_ref()
    }
    pub fn texture_mut(&mut self) -> Option<&mut Cache> {
        self.renderer.tiles.cache.as_mut()
    }
    pub fn unmount_texture(&mut self) {
        if self.renderer.tiles.cache.take().is_some() {
            self.renderer.invalidate();
        }
    }
}

// WebGL 2 guarantees at least 256 layers. Pack two or four pages per layer
// for larger budgets to keep both dimensions <= 264 even at 1024 slots.
fn atlas(slots: u32) -> [u32; 3] {
    if slots == 0 {
        return [1, 1, 1];
    }
    let cols = if slots > 256 { 2 } else { 1 };
    let rows = if slots > 512 { 2 } else { 1 };
    [cols * STRIDE, rows * STRIDE, slots.div_ceil(cols * rows)]
}
fn offset(slot: u32, [width, height, _]: [u32; 3]) -> [u32; 3] {
    let cols = width / STRIDE;
    let rows = height / STRIDE;
    [
        slot % cols * STRIDE,
        slot / cols % rows * STRIDE,
        slot / (cols * rows),
    ]
}

impl State {
    pub(super) fn prepare(&mut self, frame: &mut Frame, v: &Visibility, list: &List, clip: M4) {
        let slots = self
            .cache
            .as_ref()
            .map_or(0, |c| c.effective_budget().slots.min(c.catalog().pages));
        let size = atlas(slots);
        #[cfg(feature = "material_tiles")]
        let full = self
            .cache
            .as_ref()
            .is_some_and(|c| c.catalog().materials != 0);
        #[cfg(feature = "material_tiles")]
        let (physical, compressed, changed_format) = {
            let compressed = full && gpu::tile_bc3();
            let changed = compressed != self.compressed;
            self.compressed = compressed;
            let [w, h, layers] = size;
            (
                if full { [2 * w, 2 * h, layers] } else { size },
                compressed,
                changed,
            )
        };
        #[cfg(not(feature = "material_tiles"))]
        let (physical, compressed, changed_format) = (size, false, false);
        let moved = physical != self.allocated || changed_format;
        if moved {
            gpu::tile_field(physical, compressed);
            self.allocated = physical;
        }
        let Some(cache) = self.cache.as_mut() else {
            // Complete samplers even if the material hasn't been mounted.
            if moved {
                gpu::upload_rgba8(28, 1, 1, &[0; 4]);
            }
            return;
        };
        if moved {
            cache.replay();
        }
        let c = cache.catalog();
        let image = [c.width as f32, c.height as f32];
        frame.tiled = [
            image[0],
            image[1],
            c.max_mip as f32,
            (u32::from(c.repeat) + 2 * u32::from(c.srgb)) as f32,
        ];
        #[cfg(feature = "material_tiles")]
        let image = if full {
            // The shader and CPU both estimate derivatives in material UVs.
            // Upper flag bits carry the number of cells per axis and sets.
            frame.tiled[3] += (4 * c.material_grid() + 64 * c.materials) as f32;
            image.map(|v| v / c.material_grid() as f32)
        } else {
            image
        };
        self.demand.clear();
        let mut view = View {
            clip,
            half: [frame.size[0] * 0.5, frame.size[1] * 0.5],
            image,
            max_mip: c.max_mip,
            output: &mut self.demand,
            triangles: 8192,
        };
        for draw in &list.calls {
            let start = draw.first as usize;
            for instance in &v.instances[start..start + draw.count as usize] {
                #[cfg(feature = "material_tiles")]
                let (material, first) = {
                    let Some(id) = finish::STREAMED.checked_sub(instance.material[3] as i32) else {
                        continue;
                    };
                    if id < 0 || id as u32 >= c.materials.max(1) {
                        continue;
                    }
                    (id as u32, view.output.len())
                };
                #[cfg(not(feature = "material_tiles"))]
                if instance.material[3] != finish::STREAMED as f32 {
                    continue;
                }
                if let Some(footprint) = v.footprints.get(&(draw.geometry as usize)) {
                    view.add(footprint, instance);
                } else {
                    // A virtual mesh page need not have an independent CPU
                    // copy of its triangles. The pinned root is always valid.
                    view.output.push(Demand {
                        min: [0.; 2],
                        max: [1.; 2],
                        mip: view.max_mip.saturating_sub(1),
                    });
                }
                #[cfg(feature = "material_tiles")]
                if full {
                    remap(&mut view.output[first..], material, c.material_grid());
                }
            }
        }
        let changed = cache.update(&self.demand);
        // Upload backing stores before exposing the new slot mappings.
        for write in cache.take_uploads() {
            let at = offset(write.slot, size);
            #[cfg(feature = "material_tiles")]
            if full {
                use crate::texture_stream::{decode_plane, PAGE_BYTES, PLANE_BYTES};
                for (i, payload) in write.bytes.as_chunks::<PLANE_BYTES>().0.iter().enumerate() {
                    let [x, y, z] = at;
                    let coord = [
                        x + (i as u32 % 2) * size[0],
                        y + (i as u32 / 2) * size[1],
                        z,
                    ];
                    if compressed {
                        gpu::tile_upload(coord, payload);
                    } else {
                        self.decoded.resize(PAGE_BYTES, 0);
                        decode_plane(payload, &mut self.decoded).expect("fixed SCTILE plane");
                        gpu::tile_upload(coord, &self.decoded);
                    }
                }
                continue;
            }
            gpu::tile_upload(at, write.bytes);
        }
        if changed {
            let [w, h] = cache.table_size();
            gpu::upload_rgba8(28, w, h, cache.page_table());
        }
    }
}

/// Keep exact UVs of 1 in the assigned region after adding the cell
/// offset. 1/2^20 is well below a texel even at 16K.
#[cfg(feature = "material_tiles")]
fn remap(demand: &mut [Demand], id: u32, grid: u32) {
    for d in demand {
        for (i, origin) in [id % grid, id / grid].iter().enumerate() {
            let map = |v: f32| (*origin as f32 + v.clamp(0., 0.999999)) / grid as f32;
            d.min[i] = map(d.min[i]);
            d.max[i] = map(d.max[i]);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Point {
    p: V3,
    uv: [f32; 2],
}
pub(crate) struct Footprint {
    faces: Vec<[Point; 3]>,
    bounds: Demand,
    center: V3,
    extent: V3,
}
impl Footprint {
    pub(crate) fn new(mesh: &Mesh, center: V3, extent: V3) -> Self {
        let mut faces = Vec::new();
        if mesh.indices.len() <= 3 * 512 {
            for face in mesh.indices.as_chunks::<3>().0 {
                faces.push(face.map(|i| {
                    let v = mesh.verts[i as usize];
                    Point { p: v.p, uv: v.uv }
                }));
            }
        }
        let mut bounds = Demand {
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
            mip: 0,
        };
        for v in &mesh.verts {
            for i in 0..2 {
                bounds.min[i] = bounds.min[i].min(v.uv[i]);
                bounds.max[i] = bounds.max[i].max(v.uv[i]);
            }
        }
        Self {
            faces,
            bounds,
            center,
            extent,
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Vertex {
    p: [f32; 4],
    uv: [f32; 2],
}
impl Vertex {
    fn from_point(m: M4, q: Point) -> Self {
        let r = m.row(3);
        Self {
            p: m.transform(q.p).with(V3::from(&r).dot(q.p) + r[3]),
            uv: q.uv,
        }
    }
    fn distance(self, plane: usize) -> f32 {
        if plane & 1 == 0 {
            self.p[3] + self.p[plane / 2]
        } else {
            self.p[3] - self.p[plane / 2]
        }
    }
    fn lerp(self, b: Self, t: f32) -> Self {
        Self {
            p: std::array::from_fn(|i| self.p[i] + (b.p[i] - self.p[i]) * t),
            uv: std::array::from_fn(|i| self.uv[i] + (b.uv[i] - self.uv[i]) * t),
        }
    }
}

struct View<'a> {
    clip: M4,
    half: [f32; 2],
    image: [f32; 2],
    max_mip: u32,
    output: &'a mut Vec<Demand>,
    triangles: usize,
}
impl View<'_> {
    fn level(&self, rho: f32) -> u32 {
        (rho.max(1.).log2() as u32).min(self.max_mip)
    }
    fn add(&mut self, shape: &Footprint, instance: &Instance) {
        let [a, b, c] = instance.rows;
        let model = M4([
            a[0], b[0], c[0], 0., a[1], b[1], c[1], 0., a[2], b[2], c[2], 0., a[3], b[3], c[3], 1.,
        ]);
        let m = self.clip * model;
        let count = shape.faces.len();
        if count == 0 || count > self.triangles {
            let mut bounds = shape.bounds;
            let w = m.row(3);
            let z = V3::from(&w).dot(shape.center) + w[3];
            let mut pixels = 1f32;
            let mut texels = 0f32;
            for i in 0..2 {
                let r = V3::from(&m.row(i)).abs().dot(shape.extent);
                pixels = pixels.max(2. * r * self.half[i] / z.max(0.001));
                texels = texels.max((bounds.max[i] - bounds.min[i]) * self.image[i]);
            }
            bounds.mip = self.level(texels / pixels);
            self.output.push(bounds);
        } else {
            self.triangles -= count;
            for face in &shape.faces {
                self.clipped(face.map(|q| Vertex::from_point(m, q)));
            }
        }
    }
    fn clipped(&mut self, face: [Vertex; 3]) {
        // A triangle clipped by six planes has at most nine corners.
        let mut a = [Vertex::default(); 10];
        let mut b = a;
        a[..3].copy_from_slice(&face);
        let mut count = 3;
        for plane in 0..6 {
            let mut n = 0;
            let mut last = a[count - 1];
            let mut ld = last.distance(plane);
            for &current in &a[..count] {
                let d = current.distance(plane);
                if (d < 0. && ld > 0.) || (d > 0. && ld < 0.) {
                    b[n] = last.lerp(current, ld / (ld - d));
                    n += 1;
                }
                if d >= 0. {
                    b[n] = current;
                    n += 1;
                }
                last = current;
                ld = d;
            }
            if n < 3 {
                return;
            }
            count = n;
            std::mem::swap(&mut a, &mut b);
        }
        if a[..count].iter().any(|q| q.p[3] < 0.00001) {
            return;
        }
        for i in 2..count {
            self.triangle([a[0], a[i - 1], a[i]]);
        }
    }
    fn triangle(&mut self, f: [Vertex; 3]) {
        let xy = f.map(|v| {
            [
                v.p[0] * self.half[0] / v.p[3],
                v.p[1] * self.half[1] / v.p[3],
            ]
        });
        let (x1, y1) = (xy[1][0] - xy[0][0], xy[1][1] - xy[0][1]);
        let (x2, y2) = (xy[2][0] - xy[0][0], xy[2][1] - xy[0][1]);
        let area = (x1 * y2 - x2 * y1).abs();
        if area < 0.01 {
            return;
        }
        let mut demand = Demand::default();
        for i in 0..2 {
            demand.min[i] = f[0].uv[i].min(f[1].uv[i]).min(f[2].uv[i]);
            demand.max[i] = f[0].uv[i].max(f[1].uv[i]).max(f[2].uv[i]);
        }
        // Perspective-correct UV gradients at the corners bound the range
        // of mip levels used by an oblique face. No readback from the GPU.
        let mut lo = self.max_mip;
        let mut hi = 0;
        for sample in f {
            let d = f.map(|p| {
                [
                    (p.uv[0] - sample.uv[0]) * self.image[0] * sample.p[3] / p.p[3],
                    (p.uv[1] - sample.uv[1]) * self.image[1] * sample.p[3] / p.p[3],
                ]
            });
            let gradient = |i: usize| {
                let a = d[1][i] - d[0][i];
                let b = d[2][i] - d[0][i];
                [a * y2 - b * y1, b * x1 - a * x2]
            };
            let [u, v] = [gradient(0), gradient(1)];
            let rho = (u[0] * u[0] + v[0] * v[0])
                .max(u[1] * u[1] + v[1] * v[1])
                .sqrt()
                / area;
            let level = self.level(rho);
            lo = lo.min(level);
            hi = hi.max(level);
        }
        for mip in lo..=hi {
            self.output.push(Demand { mip, ..demand });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v;
    #[cfg(feature = "material_tiles")]
    #[test]
    fn all_material_ids_stay_inside_their_own_cell_even_at_uv_one() {
        for grid in [1, 2, 4, 8] {
            for id in 0..grid * grid {
                let mut demand = [Demand {
                    min: [-0.01, 0.],
                    max: [1., 1.02],
                    mip: 2,
                }];
                remap(&mut demand, id, grid);
                for (i, origin) in [id % grid, id / grid].into_iter().enumerate() {
                    let d = demand[0];
                    assert_eq!((d.min[i] * grid as f32).floor() as u32, origin);
                    assert_eq!((d.max[i] * grid as f32).floor() as u32, origin);
                    assert_eq!(d.mip, 2);
                }
            }
        }
        assert_eq!(finish::streamed(63), Some(-69));
        assert_eq!(finish::streamed(64), None);
    }

    #[test]
    fn address_all_slots_on_minimum_webgl2_limits() {
        assert_eq!(atlas(0), [1; 3]);
        for slots in [1, 63, 255, 256, 257, 511, 512, 513, 701, 1024] {
            let size = atlas(slots);
            assert!(size[0] <= 264 && size[1] <= 264 && size[2] <= 256);
            let mut used = std::collections::BTreeSet::new();
            for n in 0..slots {
                let xyz = offset(n, size);
                assert!(used.insert(xyz));
                assert!(
                    xyz[0] + STRIDE <= size[0] && xyz[1] + STRIDE <= size[1] && xyz[2] < size[2]
                );
            }
        }
    }
    fn rect(scale: f32, x: f32, depth: f32) -> Vec<Demand> {
        let mut out = vec![];
        let mut view = View {
            clip: M4::IDENTITY,
            half: [256.; 2],
            image: [2048.; 2],
            max_mip: 4,
            output: &mut out,
            triangles: 2,
        };
        let p = |u: f32, v: f32| Vertex {
            p: [x + (u * 2. - 1.) * scale, (v * 2. - 1.) * scale, depth, 1.],
            uv: [u, v],
        };
        view.clipped([p(0., 0.), p(1., 0.), p(1., 1.)]);
        view.clipped([p(1., 1.), p(0., 1.), p(0., 0.)]);
        out
    }
    #[test]
    fn zoom_only_requests_visible_part_of_mural() {
        assert!(rect(1., 0., 2.).is_empty());
        assert!(rect(1., 3., 0.).is_empty());
        assert!(rect(1., 0., 0.).iter().all(|d| d.mip == 2));
        let close = rect(4., -2., 0.);
        assert!(!close.is_empty());
        for item in close {
            assert_eq!(item.mip, 0);
            assert!(item.min[0] >= 0.625 && item.max[0] <= 0.875);
            assert!(item.min[1] >= 0.375 && item.max[1] <= 0.625);
        }
    }
    #[test]
    fn near_plane_clips_even_when_one_vertex_is_behind_camera() {
        let mut out = vec![];
        let mut view = View {
            clip: M4::IDENTITY,
            half: [400., 250.],
            image: [2048., 512.],
            max_mip: 4,
            output: &mut out,
            triangles: 2,
        };
        view.clipped([
            Vertex {
                p: [-1., -0.8, 0., 1.],
                uv: [0., 0.],
            },
            Vertex {
                p: [1., -0.8, 0., 1.],
                uv: [1., 0.],
            },
            Vertex {
                p: [0., 1., -1., -1.],
                uv: [0.5, 1.],
            },
        ]);
        assert!(!out.is_empty());
        for d in out {
            assert!(d.min[0] >= 0. && d.max[0] <= 1.);
            assert!(d.max[1] < 0.334);
            assert!(d.mip <= 4);
        }
    }
    #[test]
    fn scaled_instance_bounds_fallback_respects_uv_repeat() {
        let mut out = vec![];
        let mut view = View {
            clip: M4::IDENTITY,
            half: [256.; 2],
            image: [2048., 1024.],
            max_mip: 4,
            output: &mut out,
            triangles: 0,
        };
        let shape = Footprint {
            center: v(0., 0., 0.),
            extent: v(1., 1., 0.01),
            bounds: Demand {
                min: [-1., 0.],
                max: [1., 1.],
                mip: 0,
            },
            faces: vec![],
        };
        let mut instance = Instance::new(M4::IDENTITY, Default::default(), 1);
        view.add(&shape, &instance);
        instance.rows[0][0] = 4.;
        view.add(&shape, &instance);
        assert_eq!(out[0].mip, 3);
        assert_eq!(out[1].mip, 1);
        assert_eq!(out[0].min, [-1., 0.]);
    }
}
