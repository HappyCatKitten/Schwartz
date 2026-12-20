use super::*;
use crate::physics::sphere_test;

#[cfg(feature = "checkpoint")]
#[path = "../checkpoint/fabric.rs"]
mod saved;

/// Link compliance is inverse stiffness in metres per newton. Zero
/// compliance requests a rigid link subject to the iteration budget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothConfig {
    pub point_mass: f32,
    pub radius: f32,
    pub stretch: f32,
    pub shear: f32,
    pub bend: f32,
    /// Velocity decay coefficient in 1/s.
    pub damping: f32,
    pub friction: f32,
    pub substeps: u32,
    pub iterations: u32,
}

impl Default for ClothConfig {
    fn default() -> Self {
        Self {
            point_mass: 0.02,
            radius: 0.025,
            stretch: 2.0e-5,
            shear: 1.0e-4,
            bend: 0.018,
            damping: 1.6,
            friction: 0.5,
            substeps: 2,
            iterations: 5,
        }
    }
}

impl ClothConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.00001..=100.0).contains(&self.point_mass)
            || !(0.001..=5.0).contains(&self.radius)
            || ![self.stretch, self.shear, self.bend]
                .iter()
                .all(|n| (0.0..=1000.0).contains(n))
            || !(0.0..=500.0).contains(&self.damping)
            || !(0.0..=4.0).contains(&self.friction)
            || !(1..=8).contains(&self.substeps)
            || !(1..=16).contains(&self.iterations)
        {
            return Err("invalid cloth mass, radius, compliance or solver parameters".into());
        }
        Ok(())
    }
}

struct Link {
    a: usize,
    b: usize,
    rest: f32,
    alpha: f32,
    lambda: f32,
}

impl Link {
    fn project(&mut self, p: &mut [V3], pins: &[Option<Anchor>]) {
        let a_free = pins[self.a].is_none();
        let b_free = pins[self.b].is_none();
        if !a_free && !b_free {
            return;
        }
        let delta = p[self.a] - p[self.b];
        let length = delta.len();
        if length < 1e-8 {
            return;
        }
        // XPBD with equal particle masses. Multiply numerator and denominator
        // by the mass so free and pinned endpoints have weights 1 and 0.
        let w = if a_free && b_free { 2. } else { 1. };
        let dl = (self.rest - length - self.alpha * self.lambda) / (w + self.alpha);
        self.lambda += dl;
        let correction = delta * (dl / length);
        if a_free {
            p[self.a] += correction;
        }
        if b_free {
            p[self.b] -= correction;
        }
    }
}

/// A cloth surface with world-space positions. Grids have row-major indices.
/// Collision moves the cloth only. Pins may follow moving bodies.
pub struct Cloth {
    #[cfg(feature = "checkpoint")]
    recipe: [V3; 3],
    config: ClothConfig,
    columns: usize,
    rows: usize,
    positions: Vec<V3>,
    velocities: Vec<V3>,
    previous: Vec<V3>,
    pins: Vec<Option<Anchor>>,
    normals: Vec<V3>,
    indices: Vec<u32>,
    links: Vec<Link>,
    stretch_links: usize,
    candidates: Vec<usize>,
    contacts: usize,
    max_strain: f32,
    wind: V3,
}

impl Cloth {
    /// Build a grid whose first vertex is origin. The two step vectors
    /// control spacing and winding. At most 16,384 vertices in one cloth.
    pub fn grid(
        origin: V3,
        column_step: V3,
        row_step: V3,
        columns: usize,
        rows: usize,
        config: ClothConfig,
    ) -> Result<Self, String> {
        config.validate()?;
        if columns < 2 || rows < 2 || columns.saturating_mul(rows) > 16384 {
            return Err("cloth requires at least 2 by 2 and at most 16384 vertices".into());
        }
        if !valid_vec(origin)
            || !valid_vec(column_step)
            || !valid_vec(row_step)
            || column_step.len() < 0.001
            || row_step.len() < 0.001
            || column_step.norm().cross(row_step.norm()).len2() < 1e-6
        {
            return Err(
                "cloth needs finite, nonparallel step vectors at least one millimetre long".into(),
            );
        }
        let count = columns * rows;
        let mut positions = Vec::with_capacity(count);
        let mut indices = Vec::with_capacity((columns - 1) * (rows - 1) * 6);
        for y in 0..rows {
            for x in 0..columns {
                let p = origin + column_step * x as f32 + row_step * y as f32;
                if !valid_vec(p) {
                    return Err("cloth extends outside the supported coordinate range".into());
                }
                positions.push(p);
                if x + 1 < columns && y + 1 < rows {
                    let i = (x + y * columns) as u32;
                    let j = i + columns as u32;
                    indices.extend_from_slice(&[i, i + 1, j + 1, i, j + 1, j]);
                }
            }
        }
        let dt = STEP / config.substeps as f32;
        let mut links = Vec::with_capacity(6 * count);
        let mut stretch_links = 0;
        // Direct neighbours resist stretch, diagonals resist shear and
        // second neighbours approximate resistance to folding.
        for (dx, dy, compliance) in [
            (1, 0, config.stretch),
            (0, 1, config.stretch),
            (1, 1, config.shear),
            (2, 0, config.bend),
            (0, 2, config.bend),
        ] {
            let alpha = config.point_mass * compliance / (dt * dt);
            for y in 0..rows - dy {
                for x in 0..columns - dx {
                    let i = x + y * columns;
                    let mut link = |a: usize, b: usize| -> Result<(), String> {
                        let rest = (positions[a] - positions[b]).len();
                        if rest < 1e-6 {
                            return Err("cloth spacing collapses at this world position".into());
                        }
                        links.push(Link {
                            a,
                            b,
                            rest,
                            alpha,
                            lambda: 0.,
                        });
                        Ok(())
                    };
                    link(i, i + dx + columns * dy)?;
                    if dx == 1 && dy == 1 {
                        link(i + 1, i + columns)?;
                    }
                }
            }
            if dx + dy == 1 {
                stretch_links = links.len();
            }
        }
        Ok(Self {
            #[cfg(feature = "checkpoint")]
            recipe: [origin, column_step, row_step],
            config,
            columns,
            rows,
            velocities: vec![ZERO; count],
            previous: positions.clone(),
            pins: vec![None; count],
            normals: vec![column_step.cross(row_step).norm(); count],
            positions,
            indices,
            links,
            stretch_links,
            candidates: Vec::new(),
            contacts: 0,
            max_strain: 0.,
            wind: ZERO,
        })
    }

    /// Simulate an authored indexed surface, preserving vertex and face order.
    /// Each distinct edge resists stretch. Across each interior edge, a link
    /// between the opposite corners resists bending. Triangles already brace
    /// in-plane shear so the grid-specific shear compliance is unused.
    #[cfg(feature = "chaos_cloth")]
    pub fn triangles(
        positions: Vec<V3>,
        indices: Vec<u32>,
        config: ClothConfig,
    ) -> Result<Self, String> {
        config.validate()?;
        let count = positions.len();
        if !(3..=16_384).contains(&count) || !positions.iter().copied().all(valid_vec) {
            return Err("cloth requires 3 to 16384 finite vertices within 1000000 m".into());
        }
        let (faces, tail) = indices.as_chunks::<3>();
        if !tail.is_empty() || !(1..=32_768).contains(&faces.len()) {
            return Err("cloth requires 1 to 32768 indexed triangles".into());
        }
        // Sort undirected edges and their opposite vertices. This keeps the
        // XPBD solver order stable even if an exporter reorders the faces.
        let mut edges = Vec::with_capacity(indices.len());
        let mut used = vec![false; count];
        for &face in faces {
            let [a, b, c] = face.map(|i| i as usize);
            if a >= count || b >= count || c >= count {
                return Err("cloth vertex index out of bounds".into());
            }
            let ab = positions[b] - positions[a];
            let ac = positions[c] - positions[a];
            if ab.cross(ac).len2() < 1e-24 {
                return Err("degenerate cloth triangle".into());
            }
            for (i, j, opposite) in [(a, b, c), (b, c, a), (c, a, b)] {
                used[i] = true;
                edges.push(((i.min(j), i.max(j)), opposite));
            }
        }
        if used.contains(&false) {
            return Err("cloth contains unused vertices".into());
        }
        edges.sort_unstable();
        let dt = STEP / config.substeps as f32;
        let link = |a: usize, b: usize, compliance: f32| Link {
            a,
            b,
            rest: (positions[a] - positions[b]).len(),
            alpha: config.point_mass * compliance / (dt * dt),
            lambda: 0.,
        };
        let mut links = Vec::with_capacity(edges.len());
        let mut bends = Vec::new();
        for adjacent in edges.chunk_by(|x, y| x.0 == y.0) {
            let ((a, b), c) = adjacent[0];
            if adjacent.len() > 2 {
                return Err("cloth edge shared by more than two faces".into());
            }
            if let Some(&(_, d)) = adjacent.get(1) {
                if c == d {
                    return Err("duplicate cloth triangle".into());
                }
                bends.push((c, d));
            }
            let edge = link(a, b, config.stretch);
            if edge.rest < 1e-6 {
                return Err("collapsed cloth edge".into());
            }
            links.push(edge);
        }
        let stretch_links = links.len();
        bends.sort_unstable();
        bends.dedup();
        for (a, b) in bends {
            // Closed or folded meshes can already constrain these corners.
            if links[..stretch_links]
                .binary_search_by_key(&(a, b), |e| (e.a, e.b))
                .is_err()
            {
                let bend = link(a, b, config.bend);
                if bend.rest >= 1e-6 {
                    links.push(bend);
                }
            }
        }
        let mut cloth = Self {
            #[cfg(feature = "checkpoint")]
            recipe: [ZERO; 3],
            config,
            columns: 0,
            rows: 0,
            velocities: vec![ZERO; count],
            previous: positions.clone(),
            pins: vec![None; count],
            normals: vec![ZERO; count],
            positions,
            indices,
            links,
            stretch_links,
            candidates: Vec::new(),
            contacts: 0,
            max_strain: 0.,
            wind: ZERO,
        };
        cloth.update_surface();
        Ok(cloth)
    }

    pub fn config(&self) -> ClothConfig {
        self.config
    }
    /// Zero for a freeform triangle surface.
    pub fn columns(&self) -> usize {
        self.columns
    }
    /// Zero for a freeform triangle surface.
    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn positions(&self) -> &[V3] {
        &self.positions
    }
    pub fn velocities(&self) -> &[V3] {
        &self.velocities
    }
    pub fn normals(&self) -> &[V3] {
        &self.normals
    }
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
    pub fn anchors(&self) -> &[Option<Anchor>] {
        &self.pins
    }
    /// Number of free particles touching a surface on the last substep.
    pub fn contacts(&self) -> usize {
        self.contacts
    }
    /// Largest absolute fractional length change of an edge link.
    pub fn max_strain(&self) -> f32 {
        self.max_strain
    }
    pub fn wind(&self) -> V3 {
        self.wind
    }

    /// Apply a constant acceleration in world axes alongside gravity.
    pub fn set_wind(&mut self, acceleration: V3) -> Result<(), String> {
        if !acceleration.finite() || acceleration.abs().max_component() > 1000. {
            return Err("wind acceleration outside [-1000,1000] m/s²".into());
        }
        self.wind = acceleration;
        Ok(())
    }

    /// Apply a world-space impulse to one free vertex.
    pub fn impulse(&mut self, vertex: usize, impulse: V3) -> Result<(), String> {
        if !matches!(self.pins.get(vertex), Some(None)) {
            return Err("select a free cloth vertex".into());
        }
        let v = self.velocities[vertex] + impulse / self.config.point_mass;
        if !v.finite() || v.len() > 1000. {
            return Err("excessive cloth impulse".into());
        }
        self.velocities[vertex] = v;
        Ok(())
    }

    #[cfg(feature = "geometry")]
    /// Reuse a mesh buffer for CPU-side rendering. Vertex positions and
    /// normals are in world space, with UVs over the complete grid. A
    /// freeform surface has no UV layout and emits [0, 0] for each point.
    pub fn write_mesh(&self, mesh: &mut crate::mesh::Mesh, finish: crate::mesh::Finish) {
        mesh.verts.clear();
        mesh.indices.clear();
        mesh.indices.extend_from_slice(&self.indices);
        #[cfg(feature = "chaos_cloth")]
        if self.columns == 0 {
            for (&p, &n) in self.positions.iter().zip(&self.normals) {
                mesh.vertex(p, n, [0., 0.], finish);
            }
            return;
        }
        for (i, &p) in self.positions.iter().enumerate() {
            let u = (i % self.columns) as f32 / (self.columns - 1) as f32;
            let v = (i / self.columns) as f32 / (self.rows - 1) as f32;
            mesh.vertex(p, self.normals[i], [u, v], finish);
        }
    }

    pub(super) fn step(&mut self, world: &Physics, ground: &Ground, gravity: f32) {
        let c = self.config;
        let dt = STEP / c.substeps as f32;
        let decay = (-c.damping * dt).exp();
        let accel = self.wind - Y * gravity;
        for sub in 0..c.substeps {
            self.previous.copy_from_slice(&self.positions);
            for (i, p) in self.positions.iter_mut().enumerate() {
                if let Some(anchor) = self.pins[i] {
                    if let Some(target) = anchor.position(world) {
                        let left = c.substeps - sub;
                        *p = if left == 1 {
                            target
                        } else {
                            p.lerp(target, 1. / left as f32)
                        };
                    }
                } else {
                    *p += (self.velocities[i] * decay + accel * dt) * dt;
                }
            }
            for link in &mut self.links {
                link.lambda = 0.;
            }
            for iteration in 0..c.iterations {
                if iteration & 1 == 0 {
                    for link in &mut self.links {
                        link.project(&mut self.positions, &self.pins);
                    }
                } else {
                    for link in self.links.iter_mut().rev() {
                        link.project(&mut self.positions, &self.pins);
                    }
                }
            }
            self.collide(world, ground, dt);
            for (i, velocity) in self.velocities.iter_mut().enumerate() {
                *velocity = (self.positions[i] - self.previous[i]) / dt;
            }
        }
        self.update_surface();
    }

    fn update_surface(&mut self) {
        self.max_strain = 0.;
        for link in &self.links[..self.stretch_links] {
            let length = (self.positions[link.a] - self.positions[link.b]).len();
            self.max_strain = self.max_strain.max((length / link.rest - 1.).abs());
        }
        self.normals.fill(ZERO);
        for &[a, b, c] in self.indices.as_chunks::<3>().0 {
            let a = a as usize;
            let b = b as usize;
            let c = c as usize;
            let n = (self.positions[b] - self.positions[a])
                .cross(self.positions[c] - self.positions[a]);
            self.normals[a] += n;
            self.normals[b] += n;
            self.normals[c] += n;
        }
        for n in &mut self.normals {
            *n = n.norm();
        }
    }

    fn collide(&mut self, world: &Physics, ground: &Ground, dt: f32) {
        self.contacts = 0;
        self.candidates.clear();
        let mut lo = ONE * f32::INFINITY;
        let mut hi = -lo;
        for &p in self.positions.iter().chain(&self.previous) {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let r = self.config.radius;
        let friction = self.config.friction;
        world.area_query((lo + hi) * 0.5, (hi - lo).len() * 0.5 + r, |id| {
            #[cfg(feature = "chaos_channels")]
            if !world
                .channels
                .allows(id, crate::runtime::chaos_channels::PHYSICS_BODY, false)
            {
                return;
            }
            self.candidates.push(id)
        });
        let flat = ground.is_flat();
        for (i, p) in self.positions.iter_mut().enumerate() {
            if self.pins[i].is_some() {
                continue;
            }
            let mut touching = false;
            let old = self.previous[i];
            for &id in &self.candidates {
                let body = &world.bodies[id];
                let extent = body.extent + ONE * r;
                if p.min(old).x > body.p.x + extent.x
                    || p.max(old).x < body.p.x - extent.x
                    || p.min(old).y > body.p.y + extent.y
                    || p.max(old).y < body.p.y - extent.y
                    || p.min(old).z > body.p.z + extent.z
                    || p.max(old).z < body.p.z - extent.z
                {
                    continue;
                }
                let segment = *p - old;
                let travel = segment.len();
                // Catch the entry face even if the particle crosses a thin
                // obstacle completely. Otherwise resolve the finite radius.
                let sweep = if travel > r {
                    query::body_ray(body, old, segment / travel, travel)
                        .filter(|(distance, _)| *distance > 0.)
                        .map(|(distance, n)| (n, r - (travel - distance) * n.dot(segment / travel)))
                } else {
                    None
                };
                if let Some((n, depth)) =
                    sweep.or_else(|| sphere_test(*p, r, body).map(|h| (h.normal, h.depth)))
                {
                    if depth >= 0. {
                        let surface = body.point_speed(*p - body.p) * dt;
                        depenetrate(p, old + surface, n, depth, friction * body.friction);
                        touching = true;
                    }
                }
            }
            if let Some(floor) = ground.collision_height(p.x, p.z) {
                let normal = if flat {
                    Y
                } else {
                    ground.normal(p.x, p.z, 0.12)
                };
                let depth = (floor - p.y) * normal.y + r;
                if depth >= 0. {
                    depenetrate(p, old, normal, depth, friction);
                    touching = true;
                }
            }
            self.contacts += usize::from(touching);
        }
    }
}

fn depenetrate(p: &mut V3, old: V3, n: V3, depth: f32, friction: f32) {
    let displacement = *p - old;
    let slip = displacement - n * displacement.dot(n);
    let tangent = (friction * depth / slip.len().max(1e-8)).min(1.);
    *p += n * depth - slip * tangent;
}

impl Physics {
    pub fn add_cloth(&mut self, cloth: Cloth) -> Result<u32, String> {
        for &anchor in cloth.pins.iter().flatten() {
            anchor.validate(self)?;
        }
        self.constraints.cloths.insert(cloth)
    }

    pub fn pin_cloth(&mut self, id: u32, vertex: usize, anchor: Anchor) -> Result<(), String> {
        anchor.validate(self)?;
        let position = anchor.position(self);
        let cloth = self.constraints.cloths.get_mut(id).ok_or("missing cloth")?;
        let pin = cloth.pins.get_mut(vertex).ok_or("missing cloth vertex")?;
        *pin = Some(anchor);
        if let Some(p) = position {
            cloth.positions[vertex] = p;
        }
        cloth.velocities[vertex] = ZERO;
        cloth.update_surface();
        Ok(())
    }

    pub fn unpin_cloth(&mut self, id: u32, vertex: usize) -> Result<(), String> {
        let cloth = self.constraints.cloths.get_mut(id).ok_or("missing cloth")?;
        let pin = cloth.pins.get_mut(vertex).ok_or("missing cloth vertex")?;
        if pin.take().is_some() {
            cloth.velocities[vertex] = ZERO;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "chaos_cloth"))]
mod triangle_tests {
    use super::*;
    use crate::{
        mesh::{Mesh, BASE},
        terrain::STAGE,
    };

    fn patch() -> Cloth {
        Cloth::triangles(
            vec![Y * 2., Y * 2. + X, Y, Y + X],
            vec![0, 2, 1, 1, 2, 3],
            ClothConfig::default(),
        )
        .unwrap()
    }

    #[test]
    fn triangular_patch_has_unique_edges_and_one_cross_edge_bend() {
        let c = patch();
        assert_eq!((c.columns(), c.rows()), (0, 0));
        assert_eq!(c.stretch_links, 5);
        assert_eq!(c.links.len(), 6);
        let bend = &c.links[5];
        assert_eq!((bend.a, bend.b), (0, 3));
        assert_eq!(bend.rest, 2f32.sqrt());
        assert!(bend.alpha > c.links[0].alpha);
        assert!(c.normals().iter().all(|n| *n == Z));
        let mut mesh = Mesh::default();
        c.write_mesh(&mut mesh, BASE);
        c.write_mesh(&mut mesh, BASE);
        assert_eq!(mesh.indices, [0, 2, 1, 1, 2, 3]);
        assert_eq!(mesh.verts.len(), 4);
        for (i, vertex) in mesh.verts.iter().enumerate() {
            assert_eq!(vertex.p, c.positions()[i]);
            assert_eq!(vertex.n, Z);
            assert_eq!(vertex.uv, [0., 0.]);
        }
    }

    #[test]
    fn pinned_triangle_patch_flutters_then_lands_on_release() {
        let mut world = Physics::new();
        let ground = Ground::new(STAGE, 0);
        let mut patch = patch();
        patch.set_wind(Z * 4.).unwrap();
        let initial = patch.positions.clone();
        let id = world.add_cloth(patch).unwrap();
        for (i, &p) in initial[..2].iter().enumerate() {
            world.pin_cloth(id, i, Anchor::world(p)).unwrap();
        }
        for _ in 0..50 {
            world.step(&ground, 9.81);
        }
        let c = world.constraints.cloths.get(id).unwrap();
        assert_eq!(&c.positions()[..2], &initial[..2]);
        assert!(c.positions()[3].z > 0.1);
        assert!(c
            .normals()
            .iter()
            .all(|n| n.finite() && n.z < 0.999 && n.len() > 0.99));
        assert!(c.max_strain() < 0.02);
        for i in 0..2 {
            world.unpin_cloth(id, i).unwrap();
        }
        world
            .constraints
            .cloths
            .get_mut(id)
            .unwrap()
            .set_wind(ZERO)
            .unwrap();
        for _ in 0..160 {
            world.step(&ground, 9.81);
        }
        let c = world.constraints.cloths.get(id).unwrap();
        assert!(c.contacts() > 0);
        assert!(c
            .positions()
            .iter()
            .all(|p| p.y >= c.config.radius - 0.0001));
    }

    #[test]
    fn malformed_triangle_soups_fail_before_simulation() {
        let points = vec![ZERO, X, Y, Z];
        let good = vec![0, 1, 2, 0, 2, 3];
        for bad in [
            vec![],
            vec![0, 1, 2, 3],
            vec![0, 1, 2],
            vec![0, 1, 3, 0, 2, 2],
            vec![0, 1, 2, 0, 1, u32::MAX],
            vec![0, 1, 2, 0, 2, 3, 3, 2, 0],
            vec![0; 32_769 * 3],
        ] {
            assert!(Cloth::triangles(points.clone(), bad, ClothConfig::default()).is_err());
        }
        for point in [ZERO, X * 2., X * 1.1e6, X * f32::NAN] {
            assert!(Cloth::triangles(
                vec![ZERO, X, point, Z],
                good.clone(),
                ClothConfig::default()
            )
            .is_err());
        }
        let mut folded = points;
        folded.push(-Y);
        assert!(Cloth::triangles(
            folded,
            vec![0, 1, 2, 1, 0, 3, 0, 1, 4],
            ClothConfig::default()
        )
        .is_err());
        assert!(Cloth::triangles(
            vec![ZERO, X, Y],
            vec![0, 1, 2],
            ClothConfig {
                substeps: 0,
                ..ClothConfig::default()
            }
        )
        .is_err());
    }

    #[cfg(feature = "checkpoint")]
    #[test]
    fn triangle_only_game_does_not_emit_an_unreadable_grid_checkpoint() {
        use crate::{runtime::Game, scene::Scene};
        let scene = Scene::blank(STAGE, 0);
        let mut game = Game::new(&scene, &[], false);
        game.physics.add_cloth(patch()).unwrap();
        let err = crate::checkpoint::save(&scene, &game, None, &[]).unwrap_err();
        assert!(err.contains("triangular cloth"));
    }
}
