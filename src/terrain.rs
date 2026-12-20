//! A nonuniform grid concentrates triangles near the playable area. Chunks
//! retain identical boundary samples. Physics uses the same triangle diagonal.
use crate::math::*;
use crate::mesh::*;
use crate::noise::*;

pub const SIDE: usize = 640;
pub const PATCH: usize = 32;
pub const TILES: usize = SIDE / PATCH;
const STRIDE: usize = SIDE + 1;
#[path = "ground.rs"]
mod definition;
pub use definition::*;
pub struct Ground {
    pub kind: u32,
    pub seed: u32,
    #[cfg(feature = "chaos_heightfield")]
    pub(crate) heightfield: Option<Heightfield>,
    axis: Vec<f32>,
    heights: Vec<f32>,
    path: Vec<f32>,
    pub dirty: Vec<bool>,
    pub strokes: Vec<Stroke>,
}
pub fn trail(z: f32) -> f32 {
    -1.6 + 0.235 * (z - 5.) + 1.15 * (z * 0.275 + 0.39).sin()
}
fn alpine(x: f32, z: f32, seed: f32) -> (f32, f32) {
    let d = (x * x + z * z).sqrt();
    let u = x + seed;
    let w = z - seed * 1.633;
    let mut h = 0.;
    let mut path = 0.;
    if d < 240. {
        let c = fbm(u * 0.053, w * 0.053, 4);
        let b = fbm(u * 0.173 + 12., w * 0.173 + 33., 4);
        let road = (x - trail(z)).abs();
        path = (1. - smooth(0.72, 1.92, road + 0.58 * b))
            * smooth(-1., 6., z)
            * (1. - smooth(28., 45., z));
        // A sheltered cove with a sloping approach, two rocky arms and a shallow reef.
        let edge = 4.8 + 1.5 * c + 1.45 * b - 0.037 * x * x;
        let shore = z - edge;
        let hill = smooth(2., 11., road);
        let base = 0.25 + shore * 0.19 + hill * (1. + 3. * c + 1.5 * b) + 0.4 * c + 0.16 * b;
        let cove = (1. - smooth(0., 13., -shore)) * smooth(-3., 2., shore);
        h = mix(-1.9 + 0.45 * c, base, cove);
        h += smooth(21., 45., z) * (5. + 7. * c);
        h += smooth(16., 34., x + 3.4 * c + 1.4 * b)
            * (7. + 8. * c + 2.7 * b)
            * smooth(-62., -14., z);
        h += smooth(14., 34., -x + 7. * c) * (6. + 6. * c + 2. * b) * smooth(-41., -10., z);
        let island = (((x + 4.9) * 0.46).powi(2) + ((z + 14.2) * 1.28).powi(2)).sqrt();
        h += 2.35 * (1. - smooth(3.2, 7.1, island + b * 1.5));
        h += 0.082 * noise(u * 1.35, w * 1.35);
        if d < 31. {
            return (h, path);
        }
    }
    let warp = fbm(u * 0.0092, w * 0.0092, 4);
    let mid = fbm(u * 0.019 + 112., w * 0.019 - 22., 5);
    let coast =
        (x.abs() + 0.21 * (z + 28.).abs() + 21. * warp - 34.).max(d * 0.49 + warp * 31. - 54.);
    let hills =
        -3.6 + smooth(-5., 26., coast) * (14. + 10. * warp + 18. * mid) + 0.068 * coast.max(0.);
    h = mix(h, hills, smooth(31., 73., d));
    if d > 94. {
        // A broad glacial valley sits between overlapping mountain chains.
        // Cap the relief of each octave in metres so that the distant skyline
        // does not acquire ever-steeper spikes as the sample spacing grows.
        let n = fbm(u * 0.0023, w * 0.0023, 4);
        let mut a = u * 0.0028 + 0.29 * n + 0.038 * warp;
        let mut b = w * 0.0028 - 0.18 * n;
        let mut ridges = 0.;
        let mut amp = 0.56;
        for _ in 0..5 {
            ridges += amp * (0.39 - noise(a, b).abs());
            amp *= 0.51;
            (a, b) = (a * 1.72 + b * 1.21 + 9.1, b * 1.72 - a * 1.21 - 4.9);
        }
        let basin = (x + 0.16 * z + 44. * warp).abs();
        // Sharper crests begin beyond the outer forest. Their long spurs
        // split into smaller, eroded buttresses.
        let crest = smooth(446., 559., d);
        let crags = |(px, pz, top, slope): (f32, f32, f32, f32)| {
            let tx = x - px + 0.6 * seed + 34. * n + 8. * warp;
            let tz = z - pz + 0.35 * seed - 29. * n;
            let dome = top - slope * (tx * tx + tz * tz).sqrt();
            if crest == 0. {
                return dome;
            }
            let ridge = (tx + tz * 0.31).abs();
            let spur = (tz - 0.31 * tx).abs();
            let falloff = (ridge * 1.12 + spur * 0.46).max(spur * 0.92 + ridge * 0.24);
            mix(dome, top * 1.19 - slope * falloff, crest)
        };
        let mut peaks = 0.12 * d.min(1000.) + 33. * n;
        for summit in [
            (-280., -545., 192., 0.77),
            (-213., -498., 147., 0.64),
            (-117., -620., 167., 0.81),
            (45., -590., 117., 0.51),
            (234., -749., 226., 0.93),
            (324., -735., 235., 0.82),
            (422., -688., 211., 0.62),
            (-684., -420., 216., 0.64),
            (701., -221., 255., 0.71),
            (-480., 230., 190., 0.69),
            (42., 619., 230., 0.66),
            (410., 509., 160., 0.48),
        ] {
            peaks = peaks.max(crags(summit));
        }
        let near = (0.12 + 0.085 * n) * d + smooth(27., 125., basin) * 31. + 15. * warp;
        let mut far = mix(near, peaks, smooth(170., 465., d));
        far += ridges * (d * 0.24).min(106.) + 12. * mid + 13. * n;
        if crest > 0. {
            let fold = u * 0.027 + 0.43 * warp + 0.18 * mid;
            let gullies = noise(fold, w * 0.0091).abs();
            let fissures = noise(fold * 1.88, w * 0.026 + warp).abs();
            far += crest * (14. + 24. * warp - 26. * gullies - 9. * fissures);
        }
        h = mix(h, far, smooth(94., 260., d));
    }
    (h, path)
}
fn badlands(x: f32, z: f32, s: f32) -> (f32, f32) {
    let a = x + s;
    let b = z - s;
    let bend = 5. * (z * 0.04).sin();
    let dist = (x - bend).abs();
    let n = fbm(a * 0.08, b * 0.08, 4);
    let low = fbm(a * 0.022 + 20., b * 0.022 - 13., 5);
    let cliff = smooth(13., 20., dist + 6.5 * low + 1.6 * n);
    let d = (x * x + z * z).sqrt();
    let mut h = n * 0.64 + low * 1.7 + cliff * (14. + 11. * low + 1.7 * n);
    h += smooth(45., 95., d) * (0.12 + 0.23 * low) * d.min(95.);
    h += cliff * 0.55 * (h * 1.05).sin();
    if d > 65. {
        // Broad erosion benches and isolated sandstone mesas. Keep surface
        // roughness in metres independent of distance from the playable pass.
        let warp = fbm(a * 0.013, b * 0.013, 3);
        let shelf = fbm(a * 0.0043 + 0.15 * warp, b * 0.0043, 3);
        let ravine = (x + 26. * warp - 14. * (z * 0.015).sin()).abs();
        let rim = smooth(15., 38., ravine + 14. * low);
        let floor = d.min(760.) * 0.074 + 6.6 * warp + 2.7 * low;
        let walls = (0.42 + 0.58 * rim) * (17. + 14. * shelf + 3.1 * warp);
        let mut plateau = (d * 0.16).min(116.) * smooth(-0.2, 0.07, shelf + 0.12 * warp);
        for (cx, cz, rx, rz, rise) in [
            (-66., -162., 36., 41., 42.),
            (-120., -196., 43., 55., 62.),
            (-66., -294., 36., 40., 71.),
            (41., -178., 23., 36., 49.),
            (107., -237., 59., 73., 77.),
            (39., -391., 63., 61., 89.),
            (182., -38., 58., 116., 51.),
            (-212., 81., 90., 40., 73.),
            (-49., 192., 59., 55., 47.),
            (101., 261., 63., 59., 71.),
        ] {
            let tx = (x - cx + 9. * warp + 3. * low) / rx;
            let tz = (z - cz - 13. * shelf + 6. * warp) / rz;
            // Weathering eats away corners of the sandstone joints first.
            let edge = tx.abs().max(tz.abs()).max((tx.abs() + tz.abs()) * 0.68);
            let talus = 1. - smooth(0.74, 1.66, edge);
            let bluff = 1. - smooth(0.67, 0.94, edge);
            let cap = 1. - smooth(0.44, 0.58, edge + 0.12 * low);
            plateau = plateau.max(rise * (0.24 * talus + 0.62 * bluff + 0.14 * cap));
        }
        // A winding wash continues beyond the gate to the distant basin.
        let wash = (x - 0.09 * z + 9. * warp + 6. * (z * 0.027).sin()).abs();
        let cut = smooth(5., 29. + 0.037 * d, wash);
        h = mix(
            h,
            floor + (walls + plateau) * (0.10 + 0.90 * cut),
            smooth(65., 119., d),
        );
    }
    (h, 1. - smooth(0.7, 3.8, dist + n))
}
impl Ground {
    /// Only a pristine horizontal stage can be reduced to patch corners.
    /// A sculpted course may have a level pad with mountains beyond it.
    pub fn is_flat(&self) -> bool {
        self.kind == STAGE && !self.has_heightfield() && !self.is_range() && self.strokes.is_empty()
    }

    pub(crate) fn is_range(&self) -> bool {
        self.kind == STAGE && self.seed == RANGE_SEED
    }

    /// Set a level shooting apron into the side of another valley. The
    /// untouched region extends past both balconies and the recovery lane.
    pub(crate) fn range_backdrop(&mut self) {
        debug_assert_eq!(self.kind, STAGE);
        self.seed = RANGE_SEED;
        self.ensure_samples();
        for (j, &z) in self.axis.iter().enumerate() {
            for (i, &x) in self.axis.iter().enumerate() {
                let edge = (x.abs() - 14.).max((z - 6.).abs() - 14.);
                if edge <= 0. {
                    continue;
                }
                let d = (x * x + z * z).sqrt();
                let mut h = 0.;
                if d < 177. {
                    let relief = fbm(0.028 * x, 0.028 * z, 4);
                    let rock = fbm(0.081 * x, 0.081 * z, 3);
                    let slope = smooth(17., 62., x.abs() + 9. * relief);
                    h = edge * 0.063 + 3.4 * relief + 1.25 * rock;
                    h += slope * (9. + 14. * relief + 5. * rock);
                    h += smooth(17., 70., -z) * (2.1 + 6. * relief);
                    h *= smooth(0., 7., edge);
                }
                if d > 96. {
                    let scale = 0.78 + 0.34 * smooth(240., 520., d);
                    h = mix(h, scale * alpine(-z, x, 0.).0, smooth(96., 177., d));
                }
                self.heights[j * STRIDE + i] = h;
            }
        }
        self.dirty.fill(true);
    }

    pub fn new(kind: u32, seed: u32) -> Self {
        let axis = (0..STRIDE)
            .map(|i| {
                let x = i as f32 - SIDE as f32 * 0.5;
                x * 0.34 + x.signum() * 0.00022 * (x.abs() - 84.).max(0.).powi(3)
            })
            .collect::<Vec<_>>();
        // A pristine stage is a plane. Allocate its two sample arrays only
        // on the first sculpt, or when building a real landscape.
        let len = if kind <= BADLANDS { STRIDE * STRIDE } else { 0 };
        let mut heights = vec![0.; len];
        let mut path = vec![0.; len];
        if kind <= BADLANDS {
            let offset = (seed % 65536) as f32 * 0.171;
            for (j, &z) in axis.iter().enumerate() {
                for (i, &x) in axis.iter().enumerate() {
                    let k = j * STRIDE + i;
                    (heights[k], path[k]) = if kind == BADLANDS {
                        badlands(x, z, offset)
                    } else {
                        alpine(x, z, offset)
                    };
                }
            }
        }
        let mut ground = Self {
            kind,
            seed,
            #[cfg(feature = "chaos_heightfield")]
            heightfield: None,
            axis,
            heights,
            path,
            dirty: vec![true; TILES * TILES],
            strokes: Vec::new(),
        };
        if ground.is_range() {
            ground.range_backdrop();
        }
        ground
    }
    fn coord(&self, x: f32) -> usize {
        self.axis
            .partition_point(|&val| val <= x)
            .saturating_sub(1)
            .min(SIDE - 1)
    }
    fn cell(&self, x: f32, z: f32) -> (usize, f32, f32) {
        let i = self.coord(x);
        let j = self.coord(z);
        let frac =
            |p: f32, k: usize| saturate((p - self.axis[k]) / (self.axis[k + 1] - self.axis[k]));
        (j * STRIDE + i, frac(x, i), frac(z, j))
    }
    fn sample(&self, x: f32, z: f32, data: &[f32]) -> f32 {
        let (k, u, t) = self.cell(x, z);
        let (a, b, c, d) = (data[k], data[k + 1], data[k + STRIDE], data[k + STRIDE + 1]);
        if u > t {
            a + (b - a) * u + (d - b) * t
        } else {
            a + (c - a) * t + (d - c) * u
        }
    }
    fn ensure_samples(&mut self) {
        if self.heights.is_empty() {
            self.heights.resize(STRIDE * STRIDE, 0.);
            self.path.resize(STRIDE * STRIDE, 0.);
        }
    }
    pub fn height(&self, x: f32, z: f32) -> f32 {
        #[cfg(feature = "chaos_heightfield")]
        if let Some(field) = &self.heightfield {
            return field.sample(x, z).map_or(-10000., |s| s.0);
        }
        if self.kind == VOID {
            -10000.
        } else if self.heights.is_empty() {
            0.
        } else {
            self.sample(x, z, &self.heights)
        }
    }
    pub fn path(&self, x: f32, z: f32) -> f32 {
        if self.path.is_empty() {
            0.
        } else {
            self.sample(x, z, &self.path)
        }
    }
    pub fn normal(&self, x: f32, z: f32, step: f32) -> V3 {
        #[cfg(feature = "chaos_heightfield")]
        if let Some(field) = &self.heightfield {
            return field.sample(x, z).map_or(Y, |s| s.1.norm());
        }
        v(
            self.height(x - step, z) - self.height(x + step, z),
            step * 2.,
            self.height(x, z - step) - self.height(x, z + step),
        )
        .norm()
    }
    pub fn brush(&mut self, s: Stroke) {
        if self.kind == VOID {
            return;
        }
        self.ensure_samples();
        let x0 = self.coord(s.x - s.radius).max(1);
        let x1 = (self.coord(s.x + s.radius) + 1).min(SIDE - 1);
        let z0 = self.coord(s.z - s.radius).max(1);
        let z1 = (self.coord(s.z + s.radius) + 1).min(SIDE - 1);
        for j in z0..=z1 {
            for i in x0..=x1 {
                let k = j * STRIDE + i;
                let d2 = (s.x - self.axis[i]).powi(2) + (s.z - self.axis[j]).powi(2);
                if d2 >= s.radius * s.radius {
                    continue;
                }
                let intensity = s.amount * (1. - d2 / (s.radius * s.radius)).powi(2);
                let h = self.heights[k];
                match s.operation {
                    1 => {
                        let avg = (self.heights[k - 1]
                            + self.heights[k + 1]
                            + self.heights[k - STRIDE]
                            + self.heights[k + STRIDE])
                            * 0.25;
                        self.heights[k] = mix(h, avg, saturate(intensity.abs()));
                    }
                    2 => self.heights[k] = mix(h, s.target, saturate(intensity.abs())),
                    3 => self.path[k] = saturate(self.path[k] + intensity),
                    _ => self.heights[k] = (h + intensity).clamp(-300., 1500.),
                }
            }
        }
        for j in z0.saturating_sub(2) / PATCH..=((z1 + 2) / PATCH).min(TILES - 1) {
            for i in x0.saturating_sub(2) / PATCH..=((x1 + 2) / PATCH).min(TILES - 1) {
                self.dirty[j * TILES + i] = true;
            }
        }
        self.strokes.push(s);
    }
    #[cfg(feature = "renderer")]
    pub(crate) fn stage_corners(&self, tile: usize) -> [Vertex; 4] {
        let x = tile % TILES * PATCH;
        let z = tile / TILES * PATCH;
        [
            (x, z),
            (x, z + PATCH),
            (x + PATCH, z + PATCH),
            (x + PATCH, z),
        ]
        .map(|(i, j)| self.stage_vertex(i, j))
    }
    fn stage_vertex(&self, i: usize, j: usize) -> Vertex {
        Vertex {
            p: v(self.axis[i], 0., self.axis[j]),
            n: Y,
            uv: [0., -1.],
            tint: ONE,
            style: -1.,
        }
    }
    pub fn patch(&self, tile: usize) -> Mesh {
        let mut m = Mesh::empty((PATCH + 1).pow(2), PATCH * PATCH * 6);
        let x0 = tile % TILES * PATCH;
        let z0 = tile / TILES * PATCH;
        let row = (PATCH + 1) as u32;
        if self.heights.is_empty() {
            for j in z0..=z0 + PATCH {
                for i in x0..=x0 + PATCH {
                    let idx = m.verts.len() as u32;
                    m.verts.push(self.stage_vertex(i, j));
                    if i > x0 && j > z0 && self.kind != VOID {
                        m.quad(idx - row - 1, idx - 1, idx, idx - row);
                    }
                }
            }
            return m;
        }
        let plain_stage = self.kind == STAGE && !self.is_range();
        for j in z0..=z0 + PATCH {
            let a = j.saturating_sub(1);
            let b = (j + 1).min(SIDE);
            for i in x0..=x0 + PATCH {
                let l = i.saturating_sub(1);
                let r = (i + 1).min(SIDE);
                let k = j * STRIDE + i;
                let h = self.heights[k];
                let p = v(self.axis[i], h, self.axis[j]);
                let dx = self.axis[r] - self.axis[l];
                let dz = self.axis[b] - self.axis[a];
                let hl = self.heights[j * STRIDE + l];
                let hr = self.heights[j * STRIDE + r];
                let ha = self.heights[a * STRIDE + i];
                let hb = self.heights[b * STRIDE + i];
                let n = v((hl - hr) / dx, 1., (ha - hb) / dz).norm();
                let valley = ((hl + hr - 2. * h) / dx + (ha + hb - 2. * h) / dz).clamp(-0.2, 1.5);
                let ao = 1. - valley * 0.23;
                // Reserve a value below the curvature range for the plain tile surface.
                let uv = [self.path[k], if plain_stage { -1. } else { valley }];
                let idx = m.vertex(p, n, uv, Finish(ONE * ao, -1.));
                if i > x0 && j > z0 && self.kind != VOID {
                    m.quad(idx - row - 1, idx - 1, idx, idx - row);
                }
            }
        }
        m
    }
    pub fn raycast(&self, p: V3, ray: V3, limit: f32) -> Option<V3> {
        if self.kind == VOID {
            return None;
        }
        let above = |t: f32| {
            let a = p + ray * t;
            a.y - self.height(a.x, a.z)
        };
        let mut t = 0.;
        let mut clearance = above(t);
        if clearance < 0. {
            return None;
        }
        for _ in 0..1600 {
            let last = t;
            t += (0.08 + t * 0.006).max((clearance * 0.18).min(8.));
            if t > limit {
                return None;
            }
            clearance = above(t);
            if clearance <= 0. {
                let mut lo = last;
                for _ in 0..14 {
                    let mid = (lo + t) * 0.5;
                    if above(mid) > 0. {
                        lo = mid;
                    } else {
                        t = mid;
                    }
                }
                return Some(p + ray * t);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_stage_uses_analytic_samples_until_edited() {
        let mut g = Ground::new(STAGE, 42);
        assert!(g.heights.is_empty() && g.path.is_empty());
        assert_eq!(g.height(1., 7.), 0.);
        assert_eq!(g.path(0., 0.), 0.);
        let before = g.patch(0);
        #[cfg(feature = "renderer")]
        for (c, i) in g.stage_corners(0).into_iter().zip([
            0,
            PATCH * (PATCH + 1),
            (PATCH + 1).pow(2) - 1,
            PATCH,
        ]) {
            assert_eq!(c.p, before.verts[i].p);
            assert_eq!(c.uv, before.verts[i].uv);
        }
        g.brush(Stroke {
            radius: 1.2,
            amount: 1.,
            ..Default::default()
        });
        assert_eq!(g.heights.len(), STRIDE * STRIDE);
        assert_eq!(g.height(0., 0.), 1.);
        let after = g.patch(0);
        assert_eq!(before.indices, after.indices);
        for (a, b) in before.verts.iter().zip(&after.verts) {
            assert_eq!((a.p, a.n, a.tint, a.uv), (b.p, b.n, b.tint, b.uv));
        }
        let void = Ground::new(VOID, 1);
        assert_eq!(void.height(0., 0.), -10000.);
        assert!(void.patch(0).indices.is_empty());
    }
    #[test]
    fn painting_and_collision_share_samples() {
        let mut g = Ground::new(STAGE, 2);
        assert!(g.is_flat());
        let s = Stroke {
            x: 1.,
            z: 2.,
            radius: 4.,
            amount: 2.,
            operation: 0,
            target: 0.,
        };
        g.brush(s);
        assert!(!g.is_flat());
        let h = g.height(1., 2.);
        assert!((h - 2.).abs() < 0.03);
        assert!((g.raycast(v(1., 9., 2.), -Y, 15.).unwrap().y - h).abs() < 0.0001);
        g.brush(Stroke { amount: -2., ..s });
        assert!(g.height(1., 2.).abs() < 1e-6);
    }
}
