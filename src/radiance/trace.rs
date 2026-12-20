//! Transport on the surface grid. For each probe a deterministic set of
//! voxel ray intersections is cached separately from the lighting. Each
//! gather integrates irradiance for the six signed coordinate directions.
use super::*;
use crate::scene::MAX_LIGHTS;
use grid::{index, xyz, BORDER, EMPTY, SOLID, SX, SY};

const RAYS: usize = 32;
const MAX_STEPS: usize = XN + YN + ZN;
const FACES: usize = 6;
const PX: usize = XN / 2;
const PY: usize = YN / 2;
const PZ: usize = ZN / 2;

#[derive(Clone, Copy, Default, PartialEq)]
struct Local {
    position: V3,
    range: f32,
    power: V3,
    #[cfg(feature = "spotlights")]
    cone: [f32; 4],
    #[cfg(feature = "rect_lights")]
    panel: [V3; 2],
}
#[derive(Clone, PartialEq)]
pub(super) struct Lighting {
    sun: V3,
    solar: V3,
    sky: V3,
    count: usize,
    lights: [Local; MAX_LIGHTS],
}
impl Lighting {
    /// Dirty only the old and new spheres of a changed finite light.
    #[cfg(feature = "radiance_stream")]
    pub(super) fn affects(&self, before: &Self, point: V3) -> bool {
        if self.sun != before.sun || self.solar != before.solar || self.sky != before.sky {
            return true;
        }
        let touches = |l: &Local| (point - l.position).len2() <= l.range * l.range;
        (0..self.count.max(before.count)).any(|i| {
            let old = before.lights[..before.count].get(i);
            let new = self.lights[..self.count].get(i);
            old != new && (old.is_some_and(touches) || new.is_some_and(touches))
        })
    }

    pub fn from_frame(frame: &Frame) -> Self {
        let sun = V3::from(&frame.sun).norm();
        let sun = if sun.len2() > 0.5 && sun.finite() {
            sun
        } else {
            Y
        };
        let solar = V3::from(&frame.sunlight) * (frame.sun[3].max(0.) / PI);
        let sky = v(0.018, 0.027, 0.069).lerp(v(0.38, 0.47, 0.59), smooth(-0.2, 0.18, sun.y))
            * frame.sunlight[3].max(0.);
        #[cfg(feature = "surfaces")]
        let sky = sky * ONE.lerp(V3::from(&frame.sky_tint), frame.sky_tint[3]);
        let count = (frame.options[2] as usize).min(MAX_LIGHTS);
        let mut lights = [Local::default(); MAX_LIGHTS];
        for (src, dst) in frame.lights.iter().zip(&mut lights).take(count) {
            dst.position = V3::from(&src.pos_radius);
            dst.range = src.pos_radius[3];
            dst.power = V3::from(&src.power) / PI;
            #[cfg(feature = "spotlights")]
            {
                dst.cone = src.cone;
            }
            #[cfg(feature = "rect_lights")]
            if src.cone[3] < 0. {
                dst.panel = [V3::from(&src.rect_u), V3::from(&src.rect_v)];
            }
        }
        // The renderer reorders its light heap according to the eye. A
        // change in heap order alone must not trigger relighting.
        lights[..count].sort_unstable_by_key(|l| {
            (
                l.position.array().map(f32::to_bits),
                l.range.to_bits(),
                l.power.array().map(f32::to_bits),
                #[cfg(feature = "spotlights")]
                l.cone.map(f32::to_bits),
            )
        });
        Self {
            sun,
            solar,
            sky,
            count,
            lights,
        }
    }
}

#[inline]
fn sides(n: V3) -> [usize; 3] {
    [
        (n.x < 0.) as usize,
        2 + (n.y < 0.) as usize,
        4 + (n.z < 0.) as usize,
    ]
}
fn probe_pos(i: usize) -> [usize; 3] {
    [i % PX, i / (PX * PZ), (i / PX) % PZ]
}
#[inline]
fn probe_index(x: usize, y: usize, z: usize) -> usize {
    x + z * PX + y * PX * PZ
}
fn probe_cell(i: usize) -> usize {
    let [x, y, z] = probe_pos(i).map(|p| 2 * p + 1);
    index(x, y, z)
}
#[derive(Clone, Copy, Default)]
struct Lobes([V3; FACES]);
impl Lobes {
    #[inline]
    fn sample(self, n: V3) -> V3 {
        let [a, b, c] = sides(n);
        self.0[a] * (n.x * n.x) + self.0[b] * (n.y * n.y) + self.0[c] * (n.z * n.z)
    }
}
#[derive(Default, Clone, Copy)]
struct Probe {
    // Grid addresses survive changes to the order of the face array.
    // Sky and underground hits retain their two reserved sentinel values.
    links: [u16; RAYS],
    sky: [f32; FACES],
    first: Lobes,
    final_light: Lobes,
    occupied: bool,
    // One bit per ray, accumulated until this interleaved slice runs.
    dirty: u32,
    can_reuse: bool,
    refresh: bool,
    walls: [u8; 3],
}

/// Uniform-grid walk from a cell center. The same list of strides works
/// from every cell, so no per-probe divisions or ray/box tests are needed.
struct Path {
    steps: [i32; MAX_STEPS],
    exit: [[u8; PX]; 3],
    direction: V3,
    faces: [usize; 3],
    weight: [f32; 3],
}
impl Path {
    fn new(d: V3) -> Self {
        let dir = d.abs().max(ONE * 0.000001).recip();
        let delta = dir.array();
        let mut next = (dir * 0.5).array();
        let sign = |v: f32, p: usize| if v < 0. { -(p as i32) } else { p as i32 };
        let strides = [sign(d.x, 1), sign(d.y, SY), sign(d.z, SX)];
        let mut ptr = 0;
        let mut steps = [0; MAX_STEPS];
        let lengths = [XN, YN, ZN];
        let mut crossed = [0; 3];
        let mut exit = [[u8::MAX; PX]; 3];
        for (i, offset) in steps.iter_mut().enumerate() {
            let axis = if next[0] <= next[1] && next[0] <= next[2] {
                0
            } else if next[1] <= next[2] {
                1
            } else {
                2
            };
            // A probe always starts in an odd cell. Record the step where
            // this path leaves the grid from each possible probe coordinate.
            if crossed[axis] < lengths[axis] {
                let p = if strides[axis] < 0 {
                    crossed[axis]
                } else {
                    lengths[axis] - 1 - crossed[axis]
                };
                if p & 1 != 0 {
                    exit[axis][p / 2] = i as u8;
                }
                crossed[axis] += 1;
            }
            ptr += strides[axis];
            next[axis] += delta[axis];
            *offset = ptr;
        }
        Self {
            steps,
            exit,
            direction: d,
            faces: sides(d),
            weight: d.abs().array(),
        }
    }
    fn sphere() -> Vec<Self> {
        // Antipodal pairs make opposite faces see the same angular density.
        let mut rays = Vec::with_capacity(RAYS);
        for i in 0..RAYS / 2 {
            let y = (i as f32 + 0.5) * (2. / RAYS as f32);
            let r = (1. - y * y).sqrt();
            let (s, c) = (2.3999631 * i as f32 + 0.42).sin_cos();
            let d = v(r * c, y, r * s);
            rays.push(Self::new(d));
            rays.push(Self::new(-d));
        }
        let mut normalizer = [0.; FACES];
        for ray in &rays {
            for axis in 0..3 {
                normalizer[ray.faces[axis]] += ray.weight[axis];
            }
        }
        for ray in &mut rays {
            for axis in 0..3 {
                ray.weight[axis] /= normalizer[ray.faces[axis]];
            }
        }
        rays
    }
    #[inline]
    fn boundary(&self, p: [usize; 3]) -> usize {
        self.exit[0][p[0]]
            .min(self.exit[1][p[1]])
            .min(self.exit[2][p[2]]) as usize
    }
    #[inline]
    fn first(&self, grid: &Grid, start: i32, skip: usize) -> u16 {
        for &offset in &self.steps[skip..] {
            let ptr = (start + offset) as usize;
            let hit = grid.cells[ptr];
            if hit != EMPTY {
                return if hit >= SOLID { hit } else { ptr as u16 };
            }
        }
        BORDER
    }
    fn blocked(&self, grid: &Grid, start: i32, n: V3) -> bool {
        for (i, &offset) in self.steps.iter().enumerate() {
            let hit = grid.cells[(start + offset) as usize];
            if hit == EMPTY {
                continue;
            }
            if hit == BORDER {
                return false;
            }
            if hit == SOLID {
                return true;
            }
            let other = &grid.faces[hit as usize - 1];
            // Adjacent staircase cells on a slanted plane do not shadow it.
            if other.casts && (i >= 2 || other.normal.dot(n) < 0.92) {
                return true;
            }
        }
        false
    }
}

/// A short, bounded segment walk for local lights. The last half-cell
/// belongs to the source itself and is skipped.
fn occluded(grid: &Grid, start: V3, delta: V3) -> bool {
    let span = delta.abs().max_component();
    if span <= 1.5 {
        return false;
    }
    let step = delta / span;
    let mut p = start + step;
    for _ in 0..((span - 0.5).ceil() as usize).saturating_sub(1).min(XN) {
        if p.min_component() < 0. || p.x >= XN as f32 || p.y >= YN as f32 || p.z >= ZN as f32 {
            return false;
        }
        let hit = grid.cells[index(p.x as usize, p.y as usize, p.z as usize)];
        if hit == SOLID || (hit != EMPTY && grid.faces[hit as usize - 1].casts) {
            return true;
        }
        p += step;
    }
    false
}

#[derive(Default, Clone, Copy)]
struct Source {
    sides: [V3; 2],
    normal: V3,
}
#[derive(Default)]
pub(super) struct Transport {
    rays: Vec<Path>,
    probes: Vec<Probe>,
    direct: Vec<Source>,
    total: Vec<Source>,
    work: Vec<usize>,
    scrolled: bool,
    shift: [isize; 3],
    remap: Vec<u16>,
    layout: Vec<u16>,
}
impl Transport {
    /// Overlapping slots differ by a single signed offset in linear memory.
    /// Copy the overlap in-place. Slots that wrap around a row, layer or the
    /// entire field are tagged for immediate retracing before display.
    pub fn scroll(&mut self, delta: [isize; 3]) {
        let [dx, dy, dz] = delta;
        let offset = dx + (dz + dy * PZ as isize) * PX as isize;
        if offset > 0 {
            self.probes.copy_within(offset as usize.., 0);
        } else {
            self.probes
                .copy_within(..PROBES - offset.unsigned_abs(), offset.unsigned_abs());
        }
        for (i, p) in self.probes.iter_mut().enumerate() {
            let [x, y, z] = probe_pos(i).map(|a| a as isize);
            p.refresh =
                (x + dx) as usize >= PX || (y + dy) as usize >= PY || (z + dz) as usize >= PZ;
        }
        self.shift = delta.map(|k| k * 2);
        self.scrolled = true;
    }
    /// Compare the actual occupancy in the overlap before retaining any
    /// ray links. Face indices can change when surfaces at an edge leave
    /// the volume. A door moving during the scroll invalidates the reuse.
    fn remap_hits(&mut self, grid: &Grid) -> bool {
        self.remap.clear();
        self.remap.resize(grid.cells.len(), BORDER);
        let [dx, dy, dz] = self.shift;
        let span = |n: usize, d: isize| (-d).max(0) as usize..n - d.max(0) as usize;
        let xs = span(XN, dx);
        let delta = dx + dz * SX as isize + dy * SY as isize;
        for y in span(YN, dy) {
            for z in span(ZN, dz) {
                let b = index(xs.start, y, z);
                let a = (b as isize + delta) as usize;
                let old = &self.layout[a..a + xs.len()];
                let new = &grid.cells[b..b + xs.len()];
                for (i, (&from, &to)) in old.iter().zip(new).enumerate() {
                    if from == EMPTY || from == SOLID {
                        if from != to {
                            return false;
                        }
                    } else if to == EMPTY || to == SOLID {
                        return false;
                    } else {
                        self.remap[a + i] = (b + i) as u16;
                    }
                }
            }
        }
        true
    }
    // All probes use the same cell-centred paths. The inverse of
    // "hit = probe + offset" enumerates every probe whose ray could
    // touch an edited cell, including a formerly invisible blocker.
    fn local_edits(&mut self, grid: &Grid) -> bool {
        // Bound the reverse work. Large changes use the dense solver.
        let mut edits = [0usize; 128];
        let mut count = 0;
        for (ptr, (&a, &b)) in self.layout.iter().zip(&grid.cells).enumerate() {
            if a == b || (a != EMPTY && b != EMPTY && a < SOLID && b < SOLID) {
                continue;
            }
            if count == edits.len() {
                return false;
            }
            edits[count] = ptr;
            count += 1;
        }
        let mark = |probes: &mut [Probe], ptr: usize, mask: u32| {
            // Only odd X, Y, Z cell coordinates contain probes.
            if ptr & 1 != 0 {
                return;
            }
            let [x, y, z] = xyz(ptr);
            if x & y & z & 1 == 0 {
                return;
            }
            let probe = &mut probes[probe_index(x / 2, y / 2, z / 2)];
            probe.dirty |= mask;
            probe.can_reuse = false;
        };
        for &ptr in &edits[..count] {
            // When a previously buried probe reappears it needs all rays.
            mark(&mut self.probes, ptr, u32::MAX);
            for (id, ray) in self.rays.iter().enumerate() {
                for &offset in &ray.steps {
                    let source = (ptr as i32 - offset) as usize;
                    if grid.cells[source] == BORDER {
                        break;
                    }
                    mark(&mut self.probes, source, 1 << id);
                }
            }
        }
        true
    }
    pub fn invalidate(&mut self, grid: &Grid) {
        // Material edits, sub-voxel translations, and an emitter changing
        // brightness can all leave every discrete ray intersection intact.
        if !self.scrolled && self.layout == grid.cells {
            return;
        }
        if !self.scrolled && !self.layout.is_empty() && self.local_edits(grid) {
            self.layout.clone_from(&grid.cells);
            return;
        }
        let can_reuse = self.scrolled && self.remap_hits(grid);
        self.layout.clone_from(&grid.cells);
        if self.rays.is_empty() {
            self.rays = Path::sphere();
            self.probes.resize_with(PROBES, Probe::default);
        }
        for probe in &mut self.probes {
            probe.can_reuse = can_reuse && probe.dirty == 0 && !probe.refresh;
            probe.dirty = u32::MAX;
        }
    }
    pub fn active(&self) -> u32 {
        self.probes.iter().filter(|p| !p.occupied).count() as u32
    }
    /// Light both sides independently. Even a wall thinner than one voxel
    /// should not pass the sunlight landing on its exterior into a room.
    pub fn sources(&mut self, grid: &Grid, basis: Basis, light: &Lighting) {
        self.direct.resize(grid.faces.len(), Source::default());
        self.relight(grid, basis, light, 0..grid.faces.len());
    }

    /// Keep a source only if it is still the same world surface. Newly
    /// uncovered cells start with their own emission, never a departed face.
    #[cfg(feature = "radiance_stream")]
    pub(super) fn remap_sources(&mut self, grid: &Grid, matches: &[Option<usize>]) {
        self.total.clear();
        self.total
            .extend(grid.faces.iter().zip(matches).map(|(cell, previous)| {
                previous.map_or_else(
                    || Source {
                        sides: [cell.color.emission.min(ONE * 8.).max(ZERO); 2],
                        normal: cell.normal,
                    },
                    |index| self.direct[index],
                )
            }));
        std::mem::swap(&mut self.total, &mut self.direct);
    }

    pub(super) fn relight(
        &mut self,
        grid: &Grid,
        basis: Basis,
        light: &Lighting,
        indices: impl Iterator<Item = usize>,
    ) {
        let sun = Path::new(light.sun);
        let zenith = Path::new(Y);
        let mut lights = [Local::default(); MAX_LIGHTS];
        let mut count = 0;
        for l in &light.lights[..light.count] {
            let p = basis.grid(l.position);
            let outside = (p - v(XN as f32, YN as f32, ZN as f32) * 0.5).abs()
                - v(XN as f32, YN as f32, ZN as f32) * 0.5;
            if l.range <= 0. || outside.max_component() >= l.range * basis.inv {
                continue;
            }
            lights[count] = Local {
                position: p,
                range: (l.range * basis.inv).powi(2),
                power: l.power,
                #[cfg(feature = "spotlights")]
                cone: l.cone,
                #[cfg(feature = "rect_lights")]
                panel: l.panel.map(|axis| axis * (basis.inv / 3_f32.sqrt())),
            };
            count += 1;
        }
        for index in indices {
            let cell = &grid.faces[index];
            let n = cell.normal;
            let position = cell.center();
            let mut incident = [ZERO; 2];
            let nl = n.dot(light.sun);
            if light.solar.max_component() > 0.
                && nl.abs() > 0.001
                && !sun.blocked(grid, cell.ptr.into(), n)
            {
                incident[(nl < 0.) as usize] += light.solar * nl.abs();
            }
            if !zenith.blocked(grid, cell.ptr.into(), n) {
                incident[(n.y < 0.) as usize] += light.sky * (0.4 + 0.6 * n.y.abs());
            }
            for l in &lights[..count] {
                let d = l.position - position;
                let d2 = d.len2();
                #[cfg(feature = "rect_lights")]
                if l.cone[3] < 0. {
                    if d2 >= l.range {
                        continue;
                    }
                    let toward = -V3::from(&l.cone).dot(d);
                    if toward <= 0. {
                        continue;
                    }
                    // Integrate four equal-area quadrature samples. Unlike
                    // point lights, a large panel can be partially visible.
                    let [u, v] = l.panel;
                    let cutoff = (1. - (d2 / l.range).powi(2)).powi(2);
                    for ray in [d - u - v, d + u - v, d - u + v, d + u + v] {
                        let r2 = ray.len2();
                        if r2 < 1.0e-6 || occluded(grid, position, ray) {
                            continue;
                        }
                        let nl = n.dot(ray);
                        let gain = 0.25 * cutoff * toward * nl.abs()
                            / (r2 * (0.18 + r2 / (basis.inv * basis.inv)));
                        incident[(nl < 0.) as usize] += l.power * gain;
                    }
                    continue;
                }
                if d2 >= l.range || d2 < 1.0e-6 || occluded(grid, position, d) {
                    continue;
                }
                let nl = n.dot(d) / d2.sqrt();
                let fall =
                    (1. - (d2 / l.range).powi(2)).powi(2) / (0.18 + d2 / (basis.inv * basis.inv));
                #[cfg(feature = "spotlights")]
                let fall = if l.cone[3] > 0. {
                    fall * smooth(
                        l.cone[3],
                        0.72 + 0.28 * l.cone[3],
                        -V3::from(&l.cone).dot(d) / d2.sqrt(),
                    )
                } else {
                    fall
                };
                incident[(nl < 0.) as usize] += l.power * (nl.abs() * fall);
            }
            let sides = incident.map(|e| {
                (cell.color.emission + e * cell.color.diffuse)
                    .max(ZERO)
                    .min(ONE * 8.)
            });
            self.direct[index] = Source { sides, normal: n };
        }
    }

    /// A second diffuse collision samples first-bounce irradiance in
    /// front of each surface. There is no recursive gain or energy history.
    fn reflect(&mut self, grid: &Grid) {
        self.total.clone_from(&self.direct);
        for (target, cell) in self.total.iter_mut().zip(&grid.faces) {
            let p = cell.center();
            for side in 0..2 {
                let normal = if side == 0 { cell.normal } else { -cell.normal };
                let center = p + normal * 1.5;
                let x = ((center.x - 0.5) * 0.5) as usize;
                let y = ((center.y - 0.5) * 0.5) as usize;
                let z = ((center.z - 0.5) * 0.5) as usize;
                if x >= PX || y >= PY || z >= PZ {
                    continue;
                }
                let i = probe_index(x, y, z);
                let probe = &self.probes[i];
                if probe.occupied {
                    continue;
                }
                let from = v(x as f32, y as f32, z as f32) * 2. + ONE * 1.5 - p;
                if from.dot(normal) < 0.25 || occluded(grid, p, from) {
                    continue;
                }
                let bounce = probe.first.sample(normal);
                target.sides[side] =
                    (target.sides[side] + cell.color.diffuse * bounce * 0.62).min(ONE * 8.);
            }
        }
    }
    pub fn solve(
        &mut self,
        grid: &Grid,
        atlas: &mut [u8],
        start: usize,
        stride: usize,
        complete: bool,
    ) -> u32 {
        self.work.clear();
        let mut traced = 0;
        for (i, probe) in self.probes.iter_mut().enumerate() {
            let [x, y, z] = probe_pos(i);
            let ptr = probe_cell(i);
            let active = (x + 5 * y + 7 * z) % stride == start;
            if probe.dirty != 0 {
                let occupied = grid.cells[ptr] != EMPTY;
                probe.refresh |= occupied != probe.occupied;
                probe.occupied = occupied;
            }
            if !active && !probe.refresh {
                continue;
            }
            self.work.push(i);
            probe.refresh = false;
            if probe.dirty != 0 {
                let mask = std::mem::take(&mut probe.dirty);
                if probe.occupied {
                    continue;
                }
                probe.walls = [1, SY, SX].map(|d| {
                    let lo = grid.cells[ptr - d];
                    let hi = grid.cells[ptr + d];
                    (lo != EMPTY && lo != BORDER) as u8
                        | (((hi != EMPTY && hi != BORDER) as u8) << 1)
                });
                probe.sky = [0.; FACES];
                let shift = self.shift;
                let old = [
                    (x as isize + shift[0] / 2) as usize,
                    (y as isize + shift[1] / 2) as usize,
                    (z as isize + shift[2] / 2) as usize,
                ];
                for (id, ray) in self.rays.iter().enumerate() {
                    let hit = if mask & (1 << id) == 0 {
                        probe.links[id]
                    } else if probe.can_reuse {
                        let prev = probe.links[id];
                        if prev < SOLID {
                            // A hit outside the new box is now beyond its boundary.
                            self.remap[prev as usize]
                        } else {
                            let was = ray.boundary(old);
                            let now = ray.boundary([x, y, z]);
                            // An old sky ray can only hit newly exposed cells.
                            // Resume at the old boundary. Conversely a ground
                            // hit may be gone if the volume became shorter.
                            if prev == BORDER && was < now {
                                traced += 1;
                                ray.first(grid, ptr as i32, was)
                            } else if prev == SOLID && was > now {
                                traced += 1;
                                ray.first(grid, ptr as i32, 0)
                            } else {
                                prev
                            }
                        }
                    } else {
                        traced += 1;
                        ray.first(grid, ptr as i32, 0)
                    };
                    probe.links[id] = hit;
                    if hit == BORDER {
                        for axis in 0..3 {
                            probe.sky[ray.faces[axis]] += ray.weight[axis];
                        }
                    }
                }
            }
            if !probe.occupied {
                probe.first = gather(grid, &probe.links, &self.rays, &self.direct);
            }
        }
        self.reflect(grid);
        atlas[..VOXEL_BYTES].fill(0);
        for (cell, source) in grid.faces.iter().zip(&self.total) {
            let [x, y, z] = xyz(cell.ptr as usize);
            let px = x + (y % 6) * XN + (z + y / 6 * ZN) * WIDTH;
            // The volume is centered on the eye. Store its inward-facing
            // radiance for local glossy rays so sunlight hitting a thin roof
            // above the camera cannot light its underside through the slab.
            // Diffuse transport retains both sides of each cell.
            let toward_eye = v(XN as f32, YN as f32, ZN as f32) * 0.5 - cell.center();
            let value = source.sides[(toward_eye.dot(cell.normal) < 0.) as usize];
            write(atlas, px, value, 255);
        }
        // Once the last slice has finished its first bounce, all secondary
        // sources are current. Re-integrate them in one pass so a stationary
        // camera need not upload another cycle of nearly-identical atlases.
        if complete && stride > 1 {
            self.work.clear();
            self.work.extend(0..PROBES);
        }
        for &i in &self.work {
            let probe = &mut self.probes[i];
            if !probe.occupied {
                probe.final_light = gather(grid, &probe.links, &self.rays, &self.total);
            }
        }
        if self.scrolled {
            for i in 0..PROBES {
                store_probe(atlas, i, &self.probes[i]);
            }
            self.scrolled = false;
        } else {
            for &i in &self.work {
                store_probe(atlas, i, &self.probes[i]);
            }
        }
        traced as u32
    }

    pub fn sample(&self, p: V3, n: V3) -> Sample {
        let distance = p
            .min(v(XN as f32, YN as f32, ZN as f32) - p)
            .min_component();
        let coverage = smooth(2.5, 6.5, distance);
        if coverage <= 0. || n.len2() < 0.5 {
            return Sample::default();
        }
        let biased = p + n * 1.03;
        let point = ((biased - ONE * 1.5) * 0.5)
            .max(ZERO)
            .min(v(22.999, 10.999, 22.999));
        let base = point.array().map(|x| x.floor() as usize);
        let frac = point.array().map(f32::fract);
        let mut sum = Sample::default();
        for corner in 0..8 {
            let mut pos = base;
            let mut weight = 1.;
            for axis in 0..3 {
                if corner & (1 << axis) != 0 {
                    pos[axis] += 1;
                    weight *= frac[axis];
                } else {
                    weight *= 1. - frac[axis];
                }
            }
            let [x, y, z] = pos;
            let probe = &self.probes[probe_index(x, y, z)];
            if probe.occupied {
                continue;
            }
            let center = v(x as f32, y as f32, z as f32) * 2. + ONE * 1.5;
            weight *= smooth(-0.15, 0.65, n.dot(center - p));
            if weight < 0.0001 {
                continue;
            }
            // Fade toward nearby walls along each axis. A binary midpoint
            // lookup would leave a discontinuity across every voxel edge.
            for (flags, d) in probe.walls.iter().zip((biased - center).array()) {
                let side = if d < 0. { 1 } else { 2 };
                if flags & side != 0 {
                    weight *= 1. - smooth(0.35, 1.08, d.abs());
                }
            }
            let [a, b, c] = sides(n);
            sum.sky += weight
                * (probe.sky[a] * n.x * n.x + probe.sky[b] * n.y * n.y + probe.sky[c] * n.z * n.z);
            sum.bounce += probe.final_light.sample(n) * weight;
            sum.confidence += weight;
        }
        let weight = sum.confidence.max(0.0001);
        sum.sky = saturate(sum.sky / weight);
        sum.bounce *= weight.recip();
        sum.confidence = smooth(0., 0.17, weight) * coverage;
        sum
    }
}

#[inline]
fn store_probe(atlas: &mut [u8], i: usize, probe: &Probe) {
    let [x, y, z] = probe_pos(i);
    let base = (HEIGHT - 6 * PZ + z) * WIDTH + x + y * PX;
    for k in 0..6 {
        let slot = base + k * PZ * WIDTH;
        if probe.occupied {
            atlas[slot * 4..slot * 4 + 4].fill(0);
        } else {
            // Six low bits store sky visibility (0 is reserved for an invalid
            // probe). The two high bits describe adjacent negative/positive
            // walls. Duplicate the same bits on both faces of the same axis.
            let sky = 1 + (saturate(probe.sky[k]) * 62.).round() as u8;
            let alpha = sky | (probe.walls[k / 2] << 6);
            write(atlas, slot, probe.final_light.0[k], alpha);
        }
    }
}

#[inline]
fn gather(grid: &Grid, links: &[u16; RAYS], rays: &[Path], sources: &[Source]) -> Lobes {
    let mut lobes = Lobes::default();
    for (&hit, ray) in links.iter().zip(rays) {
        if hit >= SOLID {
            continue;
        }
        let source = &sources[grid.cells[hit as usize] as usize - 1];
        let value = source.sides[(source.normal.dot(ray.direction) > 0.) as usize];
        for k in 0..3 {
            lobes.0[ray.faces[k]] += value * ray.weight[k];
        }
    }
    lobes
}
#[inline]
fn write(atlas: &mut [u8], slot: usize, light: V3, alpha: u8) {
    let pack = |v: f32| ((v * 0.125).sqrt() * 255. + 0.5) as u8;
    atlas[4 * slot..4 * slot + 4].copy_from_slice(&[
        pack(light.x),
        pack(light.y),
        pack(light.z),
        alpha,
    ]);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_exit_steps_reach_the_padding_exactly() {
        let mut grid = Grid::default();
        grid.reset();
        for ray in Path::sphere() {
            for i in 0..PROBES {
                let ptr = probe_cell(i) as i32;
                let step = ray.boundary(probe_pos(i));
                let at = |s: usize| grid.cells[(ptr + ray.steps[s]) as usize];
                assert_eq!(at(step), BORDER);
                if step != 0 {
                    assert_eq!(at(step - 1), EMPTY);
                }
            }
        }
    }
}
