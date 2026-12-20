//! Bind authored LOD 0 simulation surfaces to their own resident mesh slots.
use super::{chaos::index, Game};
use crate::{
    constraints::{Anchor, Cloth, ClothConfig},
    math::{v, V3},
    scene::{kind::CUSTOM, GHOST},
};
#[cfg(feature = "renderer")]
use crate::{
    mesh::{Finish, Mesh},
    visibility::Visibility,
};

pub(super) struct Panel {
    id: u32,
    kind: u32,
    #[cfg(feature = "renderer")]
    rest: Mesh,
    #[cfg(feature = "renderer")]
    live: Mesh,
    #[cfg(feature = "renderer")]
    uploaded: bool,
}

#[cfg(feature = "renderer")]
fn surface(cloth: &Cloth, style: f32) -> Mesh {
    let n = cloth.positions().len() as u32;
    let mut mesh = Mesh::empty(n as usize * 2, cloth.indices().len() * 2);
    // Duplicate the back face so both lighting and culling work from either side.
    for sign in [1., -1.] {
        for (&p, &normal) in cloth.positions().iter().zip(cloth.normals()) {
            mesh.vertex(p, normal * sign, [0., 0.], Finish(v(0., 0., 4.), style));
        }
    }
    mesh.indices.extend_from_slice(cloth.indices());
    for face in cloth.indices().chunks_exact(3) {
        mesh.tri(face[2] + n, face[1] + n, face[0] + n);
    }
    mesh
}

impl Game {
    pub fn chaos_cloth(&mut self, row: &[f32]) -> Result<u32, String> {
        self.check_profile(row, row.len())?;
        if row.len() < 8 || self.panels.len() >= 64 {
            return Err("invalid cloth packet".into());
        }
        let kind = index(row[0])? as u32;
        let layer = index(row[1])?;
        let n = index(row[2])?;
        let k = index(row[3])?;
        let pins = index(row[4])?;
        if !(CUSTOM..CUSTOM + 256).contains(&kind)
            || layer >= 1024
            || !(3..=16384).contains(&n)
            || !(3..=98304).contains(&k)
            || pins > n
            || row.len() != 8 + n * 3 + k + pins
            || self.panels.iter().any(|p| p.kind == kind)
        {
            return Err("invalid cloth mesh".into());
        }
        let mut owners = self.actors.iter().filter(|a| a.kind == kind);
        if owners.next().is_none_or(|a| a.body != GHOST) || owners.next().is_some() {
            return Err("cloth requires a dedicated ghost mesh".into());
        }
        let end = 8 + 3 * n;
        let pos = row[8..end]
            .chunks_exact(3)
            .map(|p| v(p[0], p[1], p[2]))
            .collect();
        let indices = row[end..end + k]
            .iter()
            .map(|&i| index(i).map(|j| j as u32))
            .collect::<Result<Vec<_>, _>>()?;
        let mut cloth = Cloth::triangles(pos, indices, ClothConfig::default())?;
        cloth.set_wind(v(row[5], row[6], row[7]))?;
        let mut anchors = Vec::with_capacity(pins);
        for &i in &row[end + k..] {
            let j = index(i)?;
            let p = *cloth.positions().get(j).ok_or("invalid cloth pin")?;
            anchors.push((j, Anchor::world(p)));
        }
        #[cfg(feature = "renderer")]
        let rest = surface(&cloth, 32. + layer as f32);
        #[cfg(feature = "renderer")]
        let live = Mesh {
            verts: rest.verts.clone(),
            indices: rest.indices.clone(),
        };
        let id = self.physics.add_cloth(cloth)?;
        for (j, pin) in anchors {
            self.physics.pin_cloth(id, j, pin)?;
        }
        self.panels.push(Panel {
            id,
            kind,
            #[cfg(feature = "renderer")]
            rest,
            #[cfg(feature = "renderer")]
            live,
            #[cfg(feature = "renderer")]
            uploaded: false,
        });
        Ok(id)
    }
    pub fn cloth_wind(&mut self, id: u32, wind: V3) -> bool {
        self.panels.iter().any(|p| p.id == id)
            && self
                .physics
                .constraints
                .cloths
                .get_mut(id)
                .is_some_and(|cloth| cloth.set_wind(wind).is_ok())
    }
    pub fn cloth_point(&self, id: u32, vertex: usize) -> Option<V3> {
        if !self.panels.iter().any(|p| p.id == id) {
            return None;
        }
        self.physics
            .constraints
            .cloths
            .get(id)?
            .positions()
            .get(vertex)
            .copied()
    }
    #[cfg(feature = "renderer")]
    pub(crate) fn draw_panels(&mut self, visibility: &mut Visibility, reset: bool) {
        for panel in &mut self.panels {
            if reset {
                if panel.uploaded {
                    visibility.custom(panel.kind, &panel.rest);
                }
                continue;
            }
            let Some(cloth) = self.physics.constraints.cloths.get(panel.id) else {
                continue;
            };
            let n = cloth.positions().len();
            for (i, (&p, &normal)) in cloth.positions().iter().zip(cloth.normals()).enumerate() {
                panel.live.verts[i].p = p;
                panel.live.verts[i].n = normal;
                panel.live.verts[n + i].p = p;
                panel.live.verts[n + i].n = -normal;
            }
            if !panel.uploaded {
                visibility.custom(panel.kind, &panel.live);
                panel.uploaded = true;
            } else {
                visibility.stream_cloth(panel.kind, &panel.live);
            }
        }
    }
}
