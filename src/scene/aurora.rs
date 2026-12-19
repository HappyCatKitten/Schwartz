//! A twilight flight from the sheltered cove to the high relay station.
use super::*;

const ICE: V3 = v(0.081, 0.815, 1.);
const HULL: V3 = v(0.24, 0.33, 0.43);
const SILVER: V3 = v(0.75, 0.83, 0.90);
const AMBER: V3 = v(1., 0.55, 0.19);

// Eye positions in metres. Leave the lake in a right bank, weave across the
// tree line, then crest the western shoulder and dive to the relay station.
const LAUNCH: V3 = v(1.3, 11.8, 14.4);
const ROUTE: [V3; 15] = [
    v(-1.42, 10.6, -12.),
    v(-9.85, 10.96, -40.),
    v(0.4, 10.1, -70.),
    v(11.9, 20.25, -96.),
    v(24., 35., -126.),
    v(25., 45., -158.),
    v(13., 52., -188.),
    v(-8., 64., -218.),
    v(-26., 76., -250.),
    v(-32., 85., -282.),
    v(-24., 94., -313.),
    v(-23., 108., -343.),
    v(-38., 124., -374.),
    v(-68., 137., -405.),
    v(-97., 142., -435.),
];
const FINISH: V3 = v(-123., 132., -471.);

fn facing(dir: V3) -> V3 {
    let n = dir.norm();
    v(n.y.asin().to_degrees(), (-n.x).atan2(-n.z).to_degrees(), 0.)
}

impl Scene {
    pub(super) const FLIGHT_SEED: u32 = 6001;

    /// The scenic camera shows the first bend. During a run the same
    /// brightness reference is scaled relative to the pilot's next hoop.
    pub(crate) fn flight_brightness(group: u32) -> f32 {
        match group {
            0 | 1 => 1.,
            2 => 0.62,
            3 => 0.46,
            4 => 0.31,
            5 => 0.22,
            _ => 0.025,
        }
    }

    pub(super) fn aurora(&mut self) {
        use field::*;
        self.settings[FLY] = 1.;
        self.settings[SUN_EL] = -6.;
        self.settings[SUN_AZ] = 24.;
        self.settings[AMBIENT] = 1.24;
        self.settings[FOG] = 0.0028;
        self.settings[FOG_HEIGHT] = 60.;
        self.settings[HAZE] = 0.94;
        self.settings[MIST] = 0.67;
        self.settings[SHAFTS] = 0.;
        self.settings[WATER_RED] = 0.031;
        self.settings[WATER_GREEN] = 0.126;
        self.settings[WATER_BLUE] = 0.202;
        self.settings[WAVES] = 0.44;
        self.settings[WIND] = 0.45;
        self.settings[FOREST] = 0.94;
        self.settings[MEADOW] = 0.33;
        self.settings[SCREE] = 0.74;
        self.settings[SNOW] = 60.;
        self.settings[MOTES] = 0.;
        self.settings[BLOOM] = 0.38;
        self.settings[EXPOSURE] = 0.02;
        self.settings[CONTRAST] = 1.055;
        self.settings[SATURATION] = 1.05;
        self.settings[VIGNETTE] = 0.26;
        self.camera = Camera {
            pos: v(11.2, 9.1, 11.9),
            yaw: (-29f32).to_radians(),
            pitch: 8.5f32.to_radians(),
            fov: 64.,
        };
        self.add(Actor::new(SPAWN, LAUNCH - Y * 1.63)).rot = facing(ROUTE[0] - LAUNCH);

        // Only the centre senses a pass. The emitter has no blocking mesh,
        // and its pose does not bob or spin like a regular collectible.
        let first = self.actors.len();
        for (i, p) in ROUTE.into_iter().enumerate() {
            let prev = if i == 0 { LAUNCH } else { ROUTE[i - 1] };
            let next = ROUTE.get(i + 1).copied().unwrap_or(FINISH);
            let center = self.add(Actor::new(POINT, p));
            center.action = PICKUP;
            center.rot = facing((p - prev).norm() + (next - p).norm());
            center.speed = 0.;
            center.amplitude = 0.;
            // The low turn over open water narrows slightly before the climb.
            center.range = if i == 1 { 5.4 } else { 6.1 };
            center.group = i as u32 + 1;
            center.mat.color = ICE;
            center.mat.glow = 18. * Self::flight_brightness(center.group);
        }
        let goal = self.add(Actor::new(GATE, FINISH));
        goal.rot = facing((FINISH - ROUTE[ROUTE.len() - 1]).horiz());
        goal.size = ONE * 25.;
        goal.action = GOAL;
        goal.range = 7.6;
        goal.mat.glow = 7.;
        let finish_rot = goal.rot;
        self.summit_station(finish_rot);
        self.shoreline();
        for i in 0..ROUTE.len() {
            self.flight_ring(self.actors[first + i]);
        }
    }

    /// The frame is built from instanced hull segments. The opening is
    /// unobstructed, with the arc normal bisecting the two flight legs.
    fn flight_ring(&mut self, center: Actor) {
        const N: usize = 48;
        let mut part = |angle: f32, offset: V3, size: V3, color: V3, glow: f32, tilt: f32| {
            let basis = center.rot + Z * angle;
            let p = center.pos + Quat::euler(basis).rotate(offset);
            let a = self.add(Actor::new(BOX, p));
            // Race mode reveals the entire course. Keep the scenic view
            // free of small, overlapping silhouettes beyond the lake.
            a.flags = NO_SHADOW | if center.group > 5 { HIDDEN } else { 0 };
            a.body = GHOST;
            a.group = center.group;
            a.rot = basis + Z * tilt;
            a.size = size;
            a.mat.color = color;
            a.mat.metal = if glow > 0. { 0.06 } else { 0.4 };
            a.mat.rough = if glow > 0. { 0.37 } else { 0.25 };
            a.mat.glow = glow * Self::flight_brightness(center.group);
            a.range = 1.35;
        };
        let r = center.range + 0.32;
        let side = 2. * (PI / N as f32).tan();
        for j in 0..N {
            let angle = (j as f32 + 0.5) * (360. / N as f32);
            part(
                angle,
                v(r, 0., 0.),
                v(0.47, (r + 0.22) * side, 0.44),
                HULL,
                0.,
                0.,
            );
            part(
                angle,
                v(r - 0.108, 0., 0.19),
                v(0.25, (r - 0.1) * side * 0.973, 0.16),
                ICE,
                3.8,
                0.,
            );
            if j % 12 == 1 || j % 12 == 10 {
                part(
                    angle,
                    v(r + 0.305, 0., 0.),
                    v(0.25, 0.58, 0.39),
                    SILVER,
                    0.,
                    0.,
                );
            }
        }
        // Four catches break the light into quadrants, with paired inboard
        // pointers to make the radius easy to judge during a banked approach.
        for j in 0..4 {
            let angle = j as f32 * 90.;
            part(
                angle,
                v(r + 0.12, 0., 0.),
                v(0.86, 1.22, 0.73),
                HULL,
                0.,
                0.,
            );
            part(
                angle,
                v(r + 0.12, 0., 0.36),
                v(0.64, 1.05, 0.09),
                SILVER,
                0.,
                0.,
            );
            part(
                angle,
                v(r + 0.16, 0., 0.43),
                v(0.62, 0.80, 0.09),
                HULL,
                0.,
                0.,
            );
            for s in [-1., 1.] {
                part(
                    angle,
                    v(r + 0.14, s * 0.164, 0.48),
                    v(0.112, 0.43, 0.055),
                    ICE,
                    5.2,
                    -s * 36.,
                );
                part(
                    angle,
                    v(r + 0.15, s * 0.696, 0.),
                    v(0.62, 0.12, 0.62),
                    SILVER,
                    0.,
                    0.,
                );
            }
            part(
                angle,
                v(r + 0.62, 0., 0.),
                v(0.12, 0.78, 0.42),
                ICE,
                2.1,
                0.,
            );
        }
    }

    fn truss(&mut self, a: V3, b: V3, width: f32) {
        let span = b - a;
        let beam = self.add(Actor::new(BEAM, (a + b) * 0.5));
        beam.rot = v(
            span.horiz().len().atan2(span.y).to_degrees(),
            span.x.atan2(span.z).to_degrees(),
            0.,
        );
        beam.size = v(width, span.len(), width);
        beam.mat.color = SILVER;
        beam.body = GHOST;
        beam.flags = NO_SHADOW;
    }

    // The observation cabin sits on a truss above the service dock.
    // Its warm windows contrast with the ice-blue checkpoints.
    fn lookout(&mut self, at: V3, yaw: f32) {
        let q = Quat::euler(Y * yaw);
        let mut part = |kind: u32, local: V3, size: V3, tint: V3, glow: f32| {
            let p = at + q.rotate(local);
            let mut a = Actor::new(kind, p);
            // Posts extend from the platform down to the sloping bank.
            if kind == BEAM {
                let bottom = self.ground.height(p.x, p.z) - 0.58;
                if bottom >= p.y {
                    return;
                }
                a.size = v(size.x, p.y - bottom, size.z);
                a.pos.y = (p.y + bottom) * 0.5;
            } else {
                a.size = size;
            }
            a.rot.y = yaw;
            a.mat.color = tint;
            a.mat.glow = glow;
            a.range = 4.;
            a.body = GHOST;
            a.flags = NO_SHADOW;
            self.add(a);
        };
        let enamel = v(0.69, 0.27, 0.09);
        part(PLATFORM, -Y * 0.28, v(9.8, 0.56, 6.6), SILVER, 0.);
        part(BOX, v(-0.49, 1.64, -0.65), v(7.31, 3.28, 4.27), HULL, 0.);
        part(BOX, v(-0.49, 1.12, -0.65), v(7.64, 0.28, 4.66), enamel, 0.);
        part(BOX, v(-0.49, 3.25, -0.65), v(7.94, 0.39, 4.95), SILVER, 0.);
        part(BOX, v(-0.49, 3.54, -0.65), v(6.89, 0.22, 4.22), HULL, 0.);
        for i in -3..=3 {
            let glow = if i == 1 || i == -2 { 0.17 } else { 0.87 };
            part(
                BOX,
                v(i as f32 - 0.49, 2.1, 1.52),
                v(0.872, 1.11, 0.11),
                AMBER,
                glow,
            );
        }
        part(BOX, v(-0.49, 2.32, 1.58), v(7.03, 0.091, 0.09), HULL, 0.);
        part(BOX, v(-0.49, 2.88, 1.65), v(7.03, 0.105, 0.37), SILVER, 0.);
        part(BOX, v(-0.49, 1.45, 1.59), v(7.03, 0.097, 0.25), HULL, 0.);
        for i in -3..=3 {
            part(
                BOX,
                v(i as f32 - 0.18, 2.1, 1.58),
                v(0.058, 1.22, 0.075),
                HULL,
                0.,
            );
        }
        for i in -2..=2 {
            part(
                BOX,
                v(i as f32 * 1.38, 0.49, 2.4),
                v(0.081, 0.99, 0.081),
                SILVER,
                0.,
            );
        }
        for s in [-1., 1.] {
            for z in [-2.4, 2.4] {
                part(BEAM, v(s * 4.12, -0.27, z), v(0.51, 1., 0.62), HULL, 0.);
                part(BOX, v(s * 4.12, 0.48, z), v(0.095, 0.96, 0.095), SILVER, 0.);
            }
            part(
                BOX,
                v(s * 4.12, 0.98, 0.),
                v(0.095, 0.092, 4.86),
                SILVER,
                0.,
            );
            part(
                BOX,
                v(s * 3.667 - 0.49, 2.1, 0.13),
                v(0.081, 1.11, 1.46),
                AMBER,
                0.74,
            );
            part(LAMP, v(s * 3.74, 0., 2.55), ONE * 1.21, AMBER, 3.2);
        }
        part(BOX, v(0., 0.98, 2.4), v(8.27, 0.09, 0.09), SILVER, 0.);
        part(PYLON, v(-2.2, 3.59, -1.13), ONE * 5.65, enamel, 4.);
        part(WIND, v(1.86, 3.54, -1.69), ONE * 2.83, enamel, 0.);
        part(BOX, v(0.47, 3.93, -1.31), v(2.42, 0.58, 1.36), HULL, 0.);
        for i in 0..4 {
            part(
                BOX,
                v(i as f32 * 0.54 - 0.38, 4.1, -1.31),
                v(0.24, 0.52, 1.46),
                SILVER,
                0.,
            );
        }
        part(PLATFORM, v(0., -5.73, 0.22), v(9.44, 0.57, 6.88), HULL, 0.);
        part(
            CRATE,
            v(-2.51, -4.88, 0.73),
            v(1.54, 1.14, 1.39),
            enamel,
            0.,
        );
        part(CRATE, v(-0.88, -4.96, -0.23), v(1.26, 0.98, 1.21), HULL, 0.);
        for s in [-1., 1.] {
            part(LAMP, v(s * 4.32, -5.45, 3.17), ONE * 1.41, AMBER, 2.4);
        }
        for s in [-1., 1.] {
            let from = at + q.rotate(v(s * 4.12, -5.63, 2.4));
            self.truss(from, at + q.rotate(v(-s * 4.12, -0.36, 2.4)), 0.23);
            self.truss(from, at + q.rotate(v(s * 4.12, -0.36, -2.4)), 0.23);
        }
    }

    fn shoreline(&mut self) {
        self.lookout(v(-18.9, 7.15, -11.9), 79.);
        // Navigation lamps outline the reef in the cove.
        for (x, z, h) in [
            (-9.8, -13.1, 2.7),
            (2.1, -13.1, 2.55),
            (24., -46., 4.7),
            (-31., -77., 4.),
        ] {
            let at = self.ground.height(x, z).max(-0.28);
            let mast = self.add(Actor::new(PYLON, v(x, at - 0.21, z)));
            mast.size = ONE * h;
            mast.mat.glow = 3.4;
        }
    }

    fn summit_station(&mut self, rot: V3) {
        let q = Quat::euler(rot);
        let deck = FINISH - Y * 12.69;
        let platform = self.add(Actor::new(PLATFORM, deck - Y * 0.57));
        platform.size = v(31., 1.14, 22.);
        platform.rot = rot;
        for side in [-1., 1.] {
            for z in [-9., 0., 9.] {
                let p = deck + q.rotate(v(side * 12., 0., z));
                let footing = self.ground.height(p.x, p.z) - 1.;
                let height = p.y - footing;
                if height > 0. {
                    let support = self.add(Actor::new(BEAM, p - Y * (0.5 * height)));
                    support.rot = rot;
                    support.size = v(1.42, height, 1.63);
                }
                let post = self.add(Actor::new(LAMP, p));
                post.size = ONE * 2.15;
                post.mat.color = AMBER;
                post.mat.glow = 3.4;
            }
            // The outer support reaches down the steep slope. A pair of
            // crossed struts on each face braces the deck against the wind.
            for z in [-4.5, 4.5] {
                for s in [-1., 1.] {
                    self.truss(
                        deck + q.rotate(v(side * 12., -14., z + s * 4.5)),
                        deck + q.rotate(v(side * 12., -1., z - s * 4.5)),
                        0.46,
                    );
                }
            }
            let mast = self.add(Actor::new(PYLON, deck + q.rotate(v(side * 13.4, 0., -5.8))));
            mast.size = ONE * 10.4;
            mast.rot = rot;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flora;

    #[test]
    fn flight_apertures_clear_the_terrain_and_treetops() {
        let scene = Scene::new(4);
        let water = scene.settings[field::WATER];
        let cover = flora::cover(&scene.ground, flora::density(&scene.settings), water);
        let mut previous = LAUNCH;
        for ring in scene
            .actors
            .iter()
            .filter(|a| matches!(a.action, PICKUP | GOAL))
        {
            let frame = Quat::euler(ring.rot);
            let dir = (ring.pos - previous).norm();
            assert!(
                dir.dot(frame.rotate(-Z)) > 0.9,
                "Edge-on opening at {:?}",
                ring.pos
            );
            for i in 0..48 {
                let t = i as f32 / 48.;
                let (s, c) = (t * TAU).sin_cos();
                let rim = ring.pos + frame.rotate(v(c, s, 0.) * (ring.range + 1.));
                for p in [previous.lerp(ring.pos, t), rim] {
                    assert!(
                        p.y > water.max(scene.ground.height(p.x, p.z)) + 1.,
                        "Obstruction at {p:?}"
                    );
                }
            }
            // Bound every pine by its widest billboard and highest shoot.
            for tree in cover.iter().filter(|item| item.kind == FIR) {
                let d = ring.pos - tree.pos;
                let axis = d.horiz() + Y * (d.y - tree.size.y * 1.01).max(0.);
                let clearance = axis.len() - tree.size.x * 0.57 - ring.range;
                assert!(
                    clearance > 3.,
                    "Tree at {:?} crowds ring {}",
                    tree.pos,
                    ring.group
                );
            }
            previous = ring.pos;
        }
    }
}
