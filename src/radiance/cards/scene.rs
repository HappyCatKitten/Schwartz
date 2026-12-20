//! Source-level triangles, including authored instances and available
//! procedural geometry. No runtime LOD, culling or triangle budgets.
use super::{atlas, Capture, Finish};
use crate::{
    level::Level,
    math::*,
    mesh::Mesh,
    radiance::grid::Item,
    scene::{kind::*, Surface, GLASS},
    terrain::VOID,
};

struct Model {
    mesh: Mesh,
    bounds: (V3, V3),
}

impl Model {
    fn new(kind: u32) -> Self {
        let mesh = match kind {
            #[cfg(feature = "scans")]
            BOULDER | SLAB | CLIFF => {
                let start = ((kind - BOULDER) * 3) as usize;
                crate::mesh::formation_range(start..start + 1)
                    .pop()
                    .unwrap_or_default()
            }
            #[cfg(feature = "flora")]
            FIR => crate::flora::fir(0),
            _ => crate::prefabs::prop(kind, 0),
        };
        Self {
            bounds: mesh.bounds(),
            mesh,
        }
    }
}

impl Capture {
    pub(super) fn scene(&mut self, level: &Level, maps: &atlas::Maps) -> Result<(), &'static str> {
        let scene = &level.scene;
        let mut builtins: [Option<Model>; CUSTOM as usize] = std::array::from_fn(|_| None);
        let bounds: Vec<_> = level.meshes.iter().map(Mesh::bounds).collect();
        for a in &scene.actors {
            // Share the runtime classification of non-mesh and moving actors.
            if !a.is_visible()
                || a.flags & GLASS != 0
                || !matches!(Item::actor(a, None, None), Some((false, _)))
            {
                continue;
            }
            let (mesh, bounds) = if a.kind >= CUSTOM {
                let slot = (a.kind - CUSTOM) as usize;
                (
                    level.meshes.get(slot).ok_or("Missing custom mesh")?,
                    bounds[slot],
                )
            } else {
                let model = builtins[a.kind as usize].get_or_insert_with(|| Model::new(a.kind));
                (&model.mesh, model.bounds)
            };
            self.draw(
                mesh,
                bounds,
                M4::trs(a.pos, Quat::euler(a.rot), a.size),
                a.mat,
                maps,
            )?;
        }
        let ground = &scene.ground;
        if ground.kind == VOID {
            return Ok(());
        }
        #[cfg(feature = "flora")]
        {
            use crate::{flora, scene::field};
            let s = &scene.settings;
            let water = if s[field::WATER_ON] > 0.5 {
                s[field::WATER]
            } else {
                -1000.
            };
            for a in flora::cover(ground, flora::density(s), water) {
                if !matches!(a.kind, BOULDER | SLAB | CLIFF | FIR) {
                    continue;
                }
                let model = builtins[a.kind as usize].get_or_insert_with(|| Model::new(a.kind));
                self.draw(
                    &model.mesh,
                    model.bounds,
                    M4::trs(a.pos, a.rot, a.size),
                    a.mat,
                    maps,
                )?;
            }
        }
        #[cfg(feature = "terrain")]
        {
            use crate::terrain::{BADLANDS, STAGE, TILES};
            let color = match ground.kind {
                BADLANDS => v(0.39, 0.17, 0.075),
                STAGE => v(0.139, 0.156, 0.176),
                _ => v(0.068, 0.109, 0.054),
            };
            let mat = Surface {
                color,
                ..Default::default()
            };
            for i in 0..TILES * TILES {
                let mesh = ground.patch(i);
                self.draw(&mesh, mesh.bounds(), M4::IDENTITY, mat, maps)?;
            }
        }
        #[cfg(not(feature = "terrain"))]
        {
            // The minimal renderer represents the stage with a box.
            let model = builtins[BOX as usize].get_or_insert_with(|| Model::new(BOX));
            let m = M4::trs(-Y * 0.2, Quat::IDENTITY, v(1200., 0.4, 1200.));
            let mat = Surface {
                color: v(0.39, 0.44, 0.49),
                ..Default::default()
            };
            self.draw(&model.mesh, model.bounds, m, mat, maps)?;
        }
        Ok(())
    }

    fn draw(
        &mut self,
        mesh: &Mesh,
        (center, extent): (V3, V3),
        m: M4,
        mat: Surface,
        maps: &atlas::Maps,
    ) -> Result<(), &'static str> {
        let [x, y, z] = [m.column(0), m.column(1), m.column(2)];
        let span = x.abs() * extent.x + y.abs() * extent.y + z.abs() * extent.z;
        let half = self.config.center - self.config.origin();
        if ((m.transform(center) - self.config.center).abs() - span - half).max_component() > 0. {
            return Ok(());
        }
        // Cofactor columns are proportional to inverse-transpose for the
        // positive scales of .scw instances, including nonuniform scales.
        if let Some(plan) = &mut self.projection {
            plan.begin_object();
        }
        let normals = M4::basis(y.cross(z), z.cross(x), x.cross(y), ZERO);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let [Some(a), Some(b), Some(c)] = tri.map(|i| mesh.verts.get(i as usize)) else {
                return Err("Out-of-range surface card mesh index");
            };
            // Only woody trunks contribute to static capture. Wind-blown
            // branch cutouts use a separate foliage atlas at draw time.
            if a.style < -1. && a.style != -7. {
                continue;
            }
            let vertices = [*a, *b, *c].map(|mut v| {
                v.p = m.transform(v.p);
                v.n = normals.vector(v.n).norm();
                v
            });
            self.triangle(vertices, mat, maps)?;
        }
        Ok(())
    }
}

// Approximate untextured finishes in the same linear diffuse units as the
// runtime field. Imported styles never interpret tangent/UV1 data as RGB.
pub(super) fn basic(mat: Surface, style: i32, tint: V3, normal: V3) -> Finish {
    if style == -1 {
        return Finish {
            diffuse: mat
                .color
                .lerp(v(0.155, 0.14, 0.126), 1. - normal.y.clamp(0., 1.)),
            emission: ZERO,
        };
    }
    let base = match style {
        -7 | 0 | 4 | 6 | 8 | 9 => mat.color * tint,
        _ => tint,
    };
    let rgb = base.min(ONE).max(ZERO);
    let linear = rgb * (rgb * (rgb * 0.305306 + ONE * 0.682171) + ONE * 0.012523);
    let metal = match style {
        1 => 0.31,
        2 => 0.84,
        3 | 4 | -7 => 0.,
        5 => 0.03,
        7 => 0.7,
        _ => mat.metal,
    };
    let glow = if matches!(style, 0 | 3 | 4) {
        mat.glow
    } else {
        0.
    };
    Finish {
        diffuse: linear * (1. - saturate(metal)),
        emission: linear * glow,
    }
}
