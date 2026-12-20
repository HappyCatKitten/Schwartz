//! An immutable set of imported transforms. One spatial index, no Actor
//! state, no per-frame pose rebuilds. The same set feeds the eye, water
//! reflection and directional shadow passes at independent detail levels.
use super::*;

pub const OWNER_INSTANCES: u32 = 60007;
const LIMIT: usize = 262_144;
const WIDTH: usize = 16;

struct Placement {
    draw: Instance,
    bounds: Bounds,
    first: usize,
    distances: V3,
}

#[derive(Default)]
pub(super) struct Field {
    rows: Vec<Placement>,
    index: Index,
}

impl Field {
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }
    pub(super) fn uses(&self, model: u32) -> bool {
        self.rows.iter().any(|a| a.first == slot(CUSTOM + model, 0))
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn collect(
        &self,
        f: &Frustum,
        eye: V3,
        view: View,
        quality: u32,
        meshes: &[Geometry],
        batches: &mut [Vec<Instance>],
        #[cfg(feature = "virtual_geometry")] mut place: impl FnMut(u32, usize, Instance, bool) -> bool,
    ) {
        let q: f32 = [0.46, 0.68, 0.91, 1.18][quality.min(3) as usize];
        let detail = q * match view {
            View::Primary => 1.,
            View::SunNear => 0.52,
            View::SunFar => 0.16,
            _ => 0.36,
        };
        let reach = (q * 1.1).min(1.);
        self.index.visit(f, |i| {
            let item = &self.rows[i];
            let d2 = (item.bounds.center - eye).len2();
            let cut = item.distances;
            if d2 > sq(cut.z * reach + item.bounds.radius) {
                return;
            }
            let first = item.first;
            let near = d2 < sq(cut.x * detail);
            #[cfg(feature = "virtual_geometry")]
            if view == View::Primary || near {
                let model = ((first - slot(CUSTOM, 0)) / 3) as u32;
                if place(model, i, item.draw, near) {
                    return;
                }
            }
            let lod = if near && meshes[first + 2].index_count > 0 {
                2
            } else if d2 < sq(cut.y * detail) && meshes[first + 1].index_count > 0 {
                1
            } else {
                0
            };
            batches[first + lod].push(item.draw);
        });
    }
}
pub(crate) fn validate_placement(a: &[f32; WIDTH]) -> Result<f32, &'static str> {
    if a.iter().any(|x| !x.is_finite() || x.abs() > 1e6)
        || !(0.0..256.).contains(&a[0])
        || a[0].fract() != 0.
        || a[1] < 0.
        || a[2] < a[1]
        || a[3] < a[2]
        || !(0.0..=4.).contains(&a[14])
        || !(0.0..=1.).contains(&a[15])
    {
        return Err("Invalid instance parameters");
    }
    let axis = V3::from(&a[7..]);
    let length = axis.len2() + a[10] * a[10];
    if (length - 1.).abs() > 0.002 || a[11..14].iter().any(|x| x.abs() < 1e-5 || x.abs() > 1e4) {
        return Err("Invalid instance transform");
    }
    Ok(length)
}

impl Visibility {
    pub(super) fn clear_detail(&mut self, start: u32, count: u32) {
        for kind in CUSTOM + start..CUSTOM + start + count {
            for id in slot(kind, 1)..=slot(kind, 2) {
                if self.geometry[id].index_count > 0 {
                    self.geometry[id] = Geometry::default();
                    #[cfg(feature = "texture_stream")]
                    self.footprints.remove(&id);
                    gpu::release(id as u32);
                }
            }
        }
    }

    pub(super) fn invalidate_detail(&mut self, kind: u32) {
        self.clear_detail(kind - CUSTOM, 1);
        // Replacing a referenced base changes both bounds and material IDs.
        if self.painted.uses(kind - CUSTOM) {
            self.painted = Field::default();
            #[cfg(feature = "virtual_geometry")]
            self.virtual_geometry.clear_field_history();
        }
    }

    /// Reserve tier two for the pinned root. The existing base and medium
    /// meshes remain available outside the near radius and in shadow passes.
    #[cfg(feature = "virtual_geometry")]
    pub(crate) fn mount_detail_geometry(
        &mut self,
        model: u32,
        asset: crate::virtual_geometry::Asset,
    ) -> Result<u32, String> {
        if model >= 256 || !self.supports(CUSTOM + model) || self.painted.uses(model) {
            return Err(
                "Install instance geometry after its base and before its placements".into(),
            );
        }
        let high = slot(CUSTOM + model, 2);
        if !self.virtual_geometry.detail_only(model)
            && (self.virtual_geometry.has(model) || self.geometry[high].index_count > 0)
        {
            return Err("Mesh slot already has a virtual base or a static near tier".into());
        }
        let bounds = asset.catalog().nodes[0];
        let (generation, root) = self
            .virtual_geometry
            .install_detail(model, asset, high as u32)?;
        self.upload(high, &root);
        self.geometry[high].center = bounds.center;
        self.geometry[high].extent = bounds.extent;
        Ok(generation)
    }

    /// The base mesh always exists. Levels 1 and 2 add successively
    /// finer models, matched to a contiguous run of custom mesh slots.
    pub fn add_detail(
        &mut self,
        first: u32,
        tier: u32,
        meshes: &[Mesh],
    ) -> Result<(), &'static str> {
        if first >= 256
            || !(1..=2).contains(&tier)
            || meshes.is_empty()
            || meshes.len() > 256 - first as usize
        {
            return Err("Invalid detail range");
        }
        if !self.painted.rows.is_empty() {
            return Err("Install detail before instance bounds");
        }
        for (i, mesh) in meshes.iter().enumerate() {
            #[cfg(feature = "virtual_geometry")]
            if tier == 2 && self.virtual_geometry.detail_only(first + i as u32) {
                return Err("Near detail slot holds a virtual root");
            }
            if !self.supports(CUSTOM + first + i as u32)
                || mesh.indices.is_empty()
                || !mesh.indices.len().is_multiple_of(3)
                || mesh.indices.iter().any(|x| *x as usize >= mesh.verts.len())
                || mesh
                    .verts
                    .iter()
                    .any(|v| !v.p.finite() || v.p.abs().max_component() > 1e6)
            {
                return Err("Invalid detail mesh or missing resident model");
            }
        }
        for (i, mesh) in meshes.iter().enumerate() {
            self.upload(slot(CUSTOM + first + i as u32, tier), mesh);
        }
        Ok(())
    }

    /// Records are [slot, high end, medium end, far end, position.xyz,
    /// quaternion.xyzw, signed scale.xyz, linear tint, ambient visibility].
    /// Distances are in metres. Failure leaves the previous field intact.
    pub fn set_instances(&mut self, data: &[f32]) -> Result<(), &'static str> {
        self.painted = Field::build(&self.geometry, data, false)?;
        #[cfg(feature = "virtual_geometry")]
        self.virtual_geometry.clear_field_history();
        #[cfg(feature = "shadows")]
        {
            self.custom_changed = true;
        }
        Ok(())
    }
}

impl Field {
    pub(super) fn build(
        geometry: &[Geometry],
        data: &[f32],
        spatial_order: bool,
    ) -> Result<Self, &'static str> {
        if data.len() > LIMIT * WIDTH || !data.len().is_multiple_of(WIDTH) {
            return Err("Invalid instance count");
        }
        let mut rows = Vec::with_capacity(data.len() / WIDTH);
        for a in data.as_chunks::<WIDTH>().0 {
            let length = validate_placement(a)?;
            let first = slot(CUSTOM + a[0] as u32, 0);
            let base = geometry[first];
            if base.index_count == 0 {
                return Err("Missing instance model");
            }
            let scale = V3::from(&a[11..]);
            let axis = V3::from(&a[7..]);
            let inv = length.sqrt().recip();
            let q = Quat {
                xyz: axis * inv,
                w: a[10] * inv,
            };
            let matrix = M4::trs(V3::from(&a[4..]), q, scale);
            let center = matrix.transform(base.center);
            let mut radius = 0.01_f32;
            for g in &geometry[first..first + 3] {
                if g.index_count > 0 {
                    radius = radius.max(
                        (g.extent * scale).len() + (matrix.transform(g.center) - center).len(),
                    );
                }
            }
            let draw = Instance::new(
                matrix,
                Surface {
                    color: ONE * a[14],
                    metal: a[15],
                    ..Surface::default()
                },
                OWNER_INSTANCES,
            );
            rows.push(Placement {
                draw,
                bounds: Bounds { center, radius },
                first,
                distances: V3::from(&a[1..]),
            });
        }
        if !spatial_order {
            rows.sort_unstable_by_key(|i| crate::culling::spatial_key(i.bounds.center));
        }
        let mut index = Index::default();
        index.rebuild(&rows, |r| r.bounds);
        Ok(Self { rows, index })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> [f32; 16] {
        [
            0., 1., 3., 5., 0., 0., 0., 0., 0., 0., 1., -1., 1., 1., 1., 0.6,
        ]
    }
    fn scene() -> Visibility {
        let mut scene = Visibility::new();
        for level in 0..3 {
            scene.geometry[slot(CUSTOM, level)] = Geometry {
                index_count: 3 * (level + 1),
                extent: ONE * 0.15,
                ..Geometry::default()
            };
        }
        scene
    }
    #[test]
    fn selectable_lods_and_fallback() {
        let mut scene = scene();
        scene.set_instances(&row()).unwrap();
        for (z, count) in [(0.5, 3), (2., 2), (4., 1), (8., 0)] {
            let list = scene.collect(M4::IDENTITY, View::Primary, Z * z, 2);
            assert_eq!(list.triangles, count);
        }
        // The fixture only owns metadata. No GPU buffers were allocated.
        for level in 1..=2 {
            scene.geometry[slot(CUSTOM, level)] = Geometry::default();
        }
        assert_eq!(
            scene
                .collect(M4::IDENTITY, View::Primary, Z * 0.5, 2)
                .triangles,
            1
        );
    }
    #[test]
    fn immutable_on_error() {
        let mut scene = scene();
        scene.set_instances(&row().repeat(10_000)).unwrap();
        for (idx, value) in [
            (0, 256.),
            (0, 3.),
            (2, 0.5),
            (6, f32::NAN),
            (10, 0.),
            (11, 0.),
            (14, -1.),
            (15, 1.1),
        ] {
            let mut data = row();
            data[idx] = value;
            assert!(scene.set_instances(&data).is_err());
            assert_eq!(scene.painted.len(), 10000);
        }
        assert!(scene.set_instances(&row()[1..]).is_err());
        scene.set_instances(&[]).unwrap();
        assert_eq!(scene.painted.len(), 0);
    }
}
