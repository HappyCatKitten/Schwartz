//! Playable courses built from the same public actors as custom scenes.
use super::*;

const ORANGE: V3 = v(0.94, 0.39, 0.055);
const IVORY: V3 = v(0.91, 0.88, 0.78);
const STEEL: V3 = v(0.35, 0.41, 0.48);
const NAVY: V3 = v(0.16, 0.225, 0.28);
const CYAN: V3 = v(0.07, 0.89, 1.);

impl Scene {
    fn part(&mut self, kind: u32, at: V3, size: V3, color: V3) -> &mut Actor {
        let a = self.add(Actor::new(kind, at));
        a.size = size;
        a.mat.color = color;
        if matches!(kind, BOX | CYLINDER) {
            a.mat.metal = 0.37;
            a.mat.rough = 0.43;
        }
        a
    }

    /// Surface detail only. No tiny edges to catch a rolling ball or the player.
    fn trim(&mut self, at: V3, size: V3, color: V3) -> &mut Actor {
        let a = self.part(BOX, at, size, color);
        a.body = GHOST;
        a.flags |= NO_SHADOW;
        a
    }

    /// Height is the walking surface, independent of deck thickness.
    fn deck(&mut self, at: V3, width: f32, depth: f32, color: V3) -> &mut Actor {
        self.part(PLATFORM, at - Y * 0.24, v(width, 0.48, depth), color)
    }

    fn charge(&mut self, at: V3) {
        let a = self.add(Actor::new(CHARGE, at + Y * 1.14));
        a.phase = at.z;
        a.size = ONE * 0.93;
        a.mat.glow = 5.2;
    }

    fn support(&mut self, top: V3, width: f32, color: V3) {
        let bottom = self.ground.height(top.x, top.z) - 0.25;
        if top.y > bottom {
            self.part(
                BEAM,
                v(top.x, (top.y + bottom) * 0.5, top.z),
                v(width, top.y - bottom, width),
                color,
            );
        }
    }

    fn chevron(&mut self, from: V3, toward: V3) {
        let forward = (toward - from).horiz().norm();
        let yaw = (-forward.x).atan2(-forward.z).to_degrees();
        let axis = Quat::euler(Y * yaw);
        for s in [-1., 1.] {
            let p = from + Y * 0.016 + forward * 1.63 + axis.rotate(X * s * 0.21);
            self.trim(p, v(0.135, 0.009, 0.61), IVORY).rot.y = yaw + s * 45.;
        }
    }

    /// Each landing can be regained from ground level. The alternating side
    /// staircases let a missed jump cost just a short detour.
    fn landing(&mut self, at: V3, side: f32) {
        self.deck(at, 5.2, 5., IVORY);
        self.charge(at);
        let x = at.x + side * 1.33;
        let width = if side == 0. { 3.65 } else { 2.45 };
        let depth = if side == 0. { 7.6 } else { 8.6 };
        let start = at.z + 2.5 + depth;
        let h = self.ground.height(x, start) - 0.12;
        let flights = ((at.y - h) / 1.63).ceil();
        let rise = (at.y - h) / flights;
        for i in 0..flights as i32 {
            let t = i as f32 + 0.5;
            self.part(
                STAIR,
                v(x, h + t * rise, start - t * depth / flights),
                v(width, rise, depth / flights),
                STEEL,
            );
            if i > 0 {
                self.support(
                    v(x, h + i as f32 * rise, start - i as f32 * depth / flights),
                    0.38,
                    STEEL,
                );
            }
        }
        for sx in [-1., 1.] {
            for sz in [-1., 1.] {
                self.support(at + v(sx * 2.15, -0.42, sz * 2.03), 0.46, ORANGE);
            }
            // Short corner lights mark the edge from above and the stairs from below.
            let light = self.add(Actor::new(LAMP, at + v(sx * 2.37, 0., -2.22)));
            light.size = ONE * 0.86;
            light.mat.glow = 2.2;
            light.range = 2.8;
        }
        let flag = self.add(Actor::new(WIND, at + v(2.35, 0., 2.21)));
        flag.size = ONE * 2.7;
    }

    pub(super) fn canyon(&mut self) {
        self.camera = Camera::new(v(1.6, 4.5, 15.6), v(-2.2, 4.9, -12.), 55.);
        let spawn = self.add(self.planted(SPAWN, 0.15, 12.6, 0.));
        spawn.rot = v(3.5, 11., 0.);
        self.charge(v(-1.3, self.ground.height(-1.3, 5.3), 5.3));

        let docks = [
            v(-2.2, 3.28, -7.2),
            v(2.2, 3.48, -19.2),
            v(-4.5, 3.84, -31.2),
            v(-6.1, 4.22, -43.2),
        ];
        for (at, side) in docks.into_iter().zip([0., 1., -1., -1.]) {
            self.landing(at, side);
        }

        // Two short hops on each crossing. The first is fixed, then one
        // shuttles sideways and the last rises and falls. The orange edges
        // remain visible against the sandstone even in the canyon shadow.
        for (i, pair) in docks.windows(2).enumerate() {
            let mut at = pair[0].lerp(pair[1], 0.5);
            // Offset the last lift away from the headroom over the stairs.
            if i == 2 {
                at.x += 0.96;
            }
            self.chevron(pair[0], at);
            let pad = self.deck(at, 3.65, if i == 1 { 4.1 } else { 3.5 }, ORANGE);
            match i {
                1 => {
                    pad.action = LIFT;
                    pad.axis = X;
                    pad.amplitude = 0.92;
                    pad.speed = 1.22;
                    self.part(BOX, at - Y * 0.58, v(5.36, 0.23, 0.64), STEEL);
                    for s in [-1., 1.] {
                        self.support(at + v(s * 2.35, -0.66, 0.), 0.35, ORANGE);
                    }
                }
                2 => {
                    pad.action = LIFT;
                    pad.amplitude = 0.53;
                    pad.speed = 1.68;
                    let mut piston = *pad;
                    piston.kind = CYLINDER;
                    piston.size = v(0.76, 1.55, 0.76);
                    piston.pos = at - Y * 1.24;
                    piston.mat.color = STEEL;
                    self.add(piston);
                    let top = at.y - 1.05;
                    let bottom = self.ground.height(at.x, at.z) - 0.25;
                    self.part(
                        CYLINDER,
                        v(at.x, (top + bottom) * 0.5, at.z),
                        v(1., top - bottom, 1.),
                        ORANGE,
                    );
                }
                _ => self.support(at - Y * 0.46, 0.72, ORANGE),
            }
        }

        let finish = v(-4.65, 4.22, -53.);
        self.chevron(docks[3], finish);
        let bridge = self.deck(v(-5.3, 4.22, -50.2), 3.65, 9.3, IVORY);
        bridge.rot.y = -7.;
        self.support(v(-5.5, 3.8, -48.), 0.72, STEEL);
        let ring = self.add(Actor::new(GATE, finish + Y * 6.02));
        ring.rot.y = -6.;
        ring.size = ONE * 19.;
        ring.action = GOAL;
        ring.range = 3.4;

        // Warm beacons on the canyon floor and an outpost by the first stairs.
        for (x, z, h) in [
            (-7.6, 4.5, 6.35),
            (5.9, 0.4, 5.2),
            (-10.9, -15.5, 8.7),
            (8., -28.5, 7.8),
            (-12., -40., 9.1),
            (3.3, -44., 5.8),
        ] {
            let p = self.add(self.planted(PYLON, x, z, -0.22));
            p.size = ONE * h;
            p.rot.y = -x * 4.;
        }
        for (x, z, yaw) in [
            (3.1, 3.8, 14.),
            (4.64, 4., -6.),
            (3.9, 5.45, 25.),
            (-6.8, 1.3, 15.),
        ] {
            let crate_actor = self.add(self.planted(CRATE, x, z, 0.6));
            crate_actor.body = DYNAMIC;
            crate_actor.rot.y = yaw;
        }
    }

    /// All five bullseyes have a solid square strike plate. The raised
    /// rings, backing and core are linked trim so they follow the plate's
    /// animation without a stack of conflicting rigid-body contacts.
    fn bullseye(&mut self, at: V3, travel: f32, speed: f32) {
        let yaw = (-at.x).atan2(9.5 - at.z).to_degrees();
        let rot = Y * yaw;
        let normal = Quat::euler(rot).rotate(Z);
        let rail_height = at.y + travel.abs() + 0.62;
        let rail = at - normal * 0.43;
        self.part(
            BEAM,
            v(rail.x, rail_height * 0.5, rail.z),
            v(0.35, rail_height, 0.29),
            IVORY,
        )
        .rot = rot;
        self.part(
            PLATFORM,
            v(rail.x, 0.14, rail.z),
            v(1.78, 0.28, 1.62),
            ORANGE,
        )
        .rot = rot;
        let root = self.part(BOX, at, v(1.96, 1.96, 0.33), ORANGE);
        root.action = TARGET;
        root.rot = rot;
        root.speed = speed;
        root.amplitude = travel;
        root.bounce = 0.72;
        let id = root.id;
        for (kind, depth, size, color, glow) in [
            (BOX, 0.168, v(1.82, 1.82, 0.036), NAVY, 0.),
            (RING, 0.189, v(1.62, 1.62, 0.22), CYAN, 2.4),
            (CYLINDER, 0.194, v(1.19, 0.056, 1.19), NAVY, 0.),
            (CYLINDER, 0.228, v(0.58, 0.044, 0.58), CYAN, 3.6),
        ] {
            let a = self.part(kind, at + normal * depth, size, color);
            a.rot = rot + if kind == CYLINDER { X * 90. } else { ZERO };
            a.mat.glow = glow;
            a.range = 2.35;
            a.body = GHOST;
            a.link = id;
        }
        let q = Quat::euler(rot);
        for x in [-0.8, 0.8] {
            for y in [-0.8, 0.8] {
                let bolt = self.part(
                    CYLINDER,
                    at + q.rotate(v(x, y, 0.19)),
                    v(0.095, 0.04, 0.095),
                    IVORY,
                );
                bolt.rot = rot + X * 90.;
                bolt.body = GHOST;
                bolt.link = id;
            }
        }
        // Index marks and a pair of steel carriage bars ride with the plate.
        for i in 0..8 {
            let angle = i as f32 * 45.;
            let r = rot + Z * angle;
            let p = at + Quat::euler(r).rotate(v(0., 0.46, 0.228));
            let mark = self.trim(
                p,
                v(0.026, if i % 2 == 0 { 0.146 } else { 0.063 }, 0.01),
                IVORY,
            );
            mark.rot = r;
            mark.link = id;
        }
        for s in [-1., 1.] {
            let bar = self.trim(
                at + q.rotate(v(0., s * 0.68, -0.196)),
                v(1.81, 0.12, 0.085),
                STEEL,
            );
            bar.rot = rot;
            bar.link = id;
            // Recessed guide track and painted keep-clear brackets.
            let base = rail.horiz();
            let p = base + q.rotate(v(s * 0.62, 0.006, 0.));
            self.trim(p, v(0.09, 0.012, 2.38), NAVY).rot = rot;
            for end in [-1., 1.] {
                let p = base + q.rotate(v(s * 1.04, 0.004, end * 1.04));
                self.trim(p - q.rotate(X * s * 0.17), v(0.4, 0.008, 0.063), IVORY)
                    .rot = rot;
                self.trim(p - q.rotate(Z * end * 0.17), v(0.063, 0.008, 0.4), IVORY)
                    .rot = rot;
            }
        }
        self.trim(rail.horiz() + Y * 0.34, v(0.49, 0.12, 0.48), STEEL)
            .rot = rot;
    }

    /// Seven-segment lane markers are ordinary instanced boxes, legible in
    /// both hosts without requiring a font texture or a second UI pass.
    fn lane_number(&mut self, x: f32, lane: usize) {
        let digits = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d];
        let bars = [
            (0., 0.238, true),
            (0.135, 0.119, false),
            (0.135, -0.119, false),
            (0., -0.238, true),
            (-0.135, -0.119, false),
            (-0.135, 0.119, false),
            (0., 0., true),
        ];
        for (center, digit) in [(x - 0.208, 0), (x + 0.208, lane)] {
            for (i, (dx, dy, across)) in bars.into_iter().enumerate() {
                if digits[digit] & (1 << i) == 0 {
                    continue;
                }
                let size = if across {
                    v(0.239, 0.058, 0.02)
                } else {
                    v(0.058, 0.195, 0.02)
                };
                self.trim(v(center + dx, 6.58 + dy, -5.30), size, NAVY * 0.49);
            }
        }
    }

    /// Observation cabin with a wind flag behind the protected wall.
    fn range_station(&mut self) {
        let steel = v(0.282, 0.34, 0.39);
        let glass = v(0.14, 0.255, 0.29);
        let shell = self.trim(v(7.1, 4.02, -8.65), v(6.7, 10.04, 4.45), IVORY * 0.85);
        shell.flags &= !NO_SHADOW;
        self.trim(v(7.1, 8.18, -6.39), v(6.48, 1.36, 0.12), glass)
            .mat
            .rough = 0.12;
        for i in -3..=3 {
            self.trim(
                v(7.1 + i as f32 * 1.04, 8.18, -6.19),
                v(0.103, 1.5, 0.19),
                steel,
            );
        }
        let roof = self.trim(v(7.1, 9.12, -8.55), v(7.35, 0.31, 5.67), steel);
        roof.flags &= !NO_SHADOW;
        self.trim(v(7.1, 8.925, -5.95), v(7.2, 0.09, 0.39), ORANGE);
        for i in 0..4 {
            self.trim(
                v(8.15, 9.36 + i as f32 * 0.155, -8.21),
                v(1.65, 0.12, 1.53),
                steel,
            );
        }
        let wind = self.add(Actor::new(WIND, v(4.5, 9.2, -6.65)));
        wind.size = ONE * 2.53;
        wind.body = GHOST;

        // Shielded floodlights on the opposite side of the gallery.
        for x in [-8.7, -5.55] {
            self.trim(v(x, 4.46, -6.55), v(0.175, 8.93, 0.175), STEEL);
            self.trim(v(x, 8.51, -6.43), v(1.66, 0.70, 0.26), NAVY);
            for sx in [-1., 1.] {
                let p = v(x + sx * 0.384, 8.49, -6.26);
                let lens = self.trim(p, v(0.665, 0.473, 0.101), IVORY);
                lens.rot.x = 11.;
                lens.mat.glow = 1.27;
                lens.range = 1.9;
            }
            self.trim(v(x, 8.89, -6.34), v(1.71, 0.09, 0.62), STEEL);
        }
    }

    fn range_wall(&mut self) {
        // A corrugated backstop with a clear throw lane and open sky.
        for k in -3..=3 {
            let x = k as f32 * 3.6;
            self.part(BOX, v(x, 3.52, -5.7), v(3.56, 7.04, 0.42), NAVY);
            // Thin sheet-metal facing picks up the weathered paint finish
            // on the beams. The block behind it is the solid backstop.
            let facing = self.part(BEAM, v(x, 3.68, -5.47), v(3.37, 4.56, 0.05), NAVY * 1.21);
            facing.body = GHOST;
            facing.flags |= NO_SHADOW;
            facing.mat.rough = 0.69;
            self.part(BOX, v(x, 6.58, -5.42), v(3.53, 0.84, 0.2), IVORY * 0.93);
            let plinth = self.part(
                BOX,
                v(x, 0.65, -5.39),
                v(3.5, 1.3, 0.26),
                v(1.33, 1.48, 1.67),
            );
            plinth.mat.texture = 0;
            plinth.mat.metal = 0.;
            plinth.mat.rough = 0.79;
            for j in -2..=2 {
                self.trim(
                    v(x + j as f32 * 0.64, 3.7, -5.46),
                    v(0.047, 4.76, 0.09),
                    NAVY * 0.72,
                );
            }
            self.trim(v(x, 4.07, -5.38), v(3.5, 0.093, 0.15), STEEL * 0.72);
            self.trim(v(x, 2.42, -5.38), v(3.5, 0.093, 0.15), STEEL * 0.72);
            self.trim(v(x, 5.9, -5.436), v(3.55, 0.18, 0.11), ORANGE);
            let lane = [1, 0, 2, 3, 4, 0, 5][(k + 3) as usize];
            if lane != 0 {
                self.lane_number(x, lane);
                for s in [-1., 1.] {
                    self.trim(v(x + s * 1.09, 6.57, -5.28), v(0.81, 0.265, 0.128), NAVY);
                    let light =
                        self.trim(v(x + s * 1.09, 6.57, -5.2), v(0.69, 0.122, 0.093), IVORY);
                    light.mat.glow = 2.2;
                    light.range = 1.05;
                }
            } else {
                self.trim(v(x, 6.57, -5.29), v(2.95, 0.65, 0.11), NAVY * 0.46);
                for i in -1..=1 {
                    self.trim(
                        v(x, 6.57 + i as f32 * 0.166, -5.19),
                        v(2.77, 0.073, 0.16),
                        STEEL,
                    )
                    .rot
                    .x = -21.;
                }
                for s in [-1., 1.] {
                    let brace = self.trim(v(x, 3.68, -5.16), v(0.144, 5.29, 0.17), STEEL);
                    brace.rot.z = s * 36.;
                    brace.flags &= !NO_SHADOW;
                }
            }
        }
        for i in -4..4 {
            let x = (i as f32 + 0.5) * 3.6;
            self.part(BEAM, v(x, 3.85, -5.09), v(0.31, 7.7, 0.57), STEEL);
            for y in [1.32, 4.07, 5.86] {
                self.trim(v(x, y, -4.78), v(0.415, 0.415, 0.094), NAVY);
                self.trim(v(x, y, -4.72), v(0.207, 0.207, 0.063), STEEL)
                    .rot
                    .z = 45.;
            }
            self.trim(v(x, 0.27, -5.085), v(0.49, 0.54, 0.76), STEEL);
        }
        for y in [1.32, 7.23] {
            self.part(BEAM, v(0., y, -5.1), v(0.34, 25.9, 0.42), STEEL)
                .rot
                .z = 90.;
        }
        for s in [-1., 1.] {
            for z in [-2.4, 3.6, 9.6, 15.6] {
                let side = self.part(
                    BOX,
                    v(s * 12.8, 1.22, z),
                    v(0.43, 2.44, 5.92),
                    v(0.52, 0.93, 1.79),
                );
                side.mat.texture = 3;
                self.part(BOX, v(s * 12.8, 2.5, z), v(0.57, 0.17, 5.95), ORANGE);
                self.part(BEAM, v(s * 12.42, 2., z - 2.95), v(0.37, 4., 0.38), IVORY);
            }
            for z in [-4.3, 11.8] {
                let tower = self.add(Actor::new(PYLON, v(s * 11., 0., z)));
                tower.size = ONE * 8.6;
            }
            // Side firing balconies and waist-high rails on their outer edges.
            self.part(STAIR, v(s * 10.4, 0.78, 7.7), v(2.62, 1.56, 3.6), STEEL);
            self.deck(v(s * 10.4, 1.56, 3.1), 2.62, 5.6, IVORY);
            for z in [0.55, 5.58] {
                self.part(BEAM, v(s * 11.6, 1.33, z), v(0.18, 2.66, 0.18), ORANGE);
                self.part(BEAM, v(s * 9.34, 0.55, z), v(0.26, 1.1, 0.26), STEEL);
            }
            self.part(BOX, v(s * 11.6, 2.66, 3.1), v(0.14, 0.14, 5.2), IVORY);

            // Embedded markings designate the firing line and side lanes.
            self.trim(v(s * 4.05, 0.003, 8.), v(7.84, 0.006, 0.115), IVORY);
            self.trim(v(s * 8., 0.003, 4.), v(0.08, 0.006, 8.), IVORY);
            for i in 0..12 {
                self.trim(
                    v(s * (0.6 + i as f32 * 0.61), 0.003, 7.71),
                    v(0.31, 0.006, 0.29),
                    ORANGE,
                )
                .rot
                .y = s * 22.;
            }
        }
    }

    pub(super) fn playground(&mut self) {
        use field::*;
        self.settings[FOREST] = 0.32;
        self.settings[MEADOW] = 0.15;
        self.settings[SCREE] = 0.23;
        self.settings[CLOUDS] = 0.92;
        self.settings[FOG] = 0.0037;
        self.settings[SNOW] = 112.;
        self.settings[SUN_AZ] = -118.;
        self.settings[SUN_EL] = 28.;
        self.settings[SUN_POWER] = 6.9;
        self.settings[SUN_WARMTH] = 0.74;
        self.settings[AMBIENT] = 0.86;
        self.ground.range_backdrop();
        self.settings[SEED] = self.ground.seed as f32;
        self.camera = Camera::new(v(0.9, 3.7, 12.5), v(0., 2.05, 0.), 55.);
        let spawn = self.add(Actor::new(SPAWN, v(0., 0., 9.5)));
        spawn.rot.x = 4.;
        self.range_wall();
        self.bullseye(v(0., 1.61, 3.), 0., 0.);
        for s in [-1., 1.] {
            self.bullseye(v(s * 5.91, 1.97, 2.46), 0., 0.);
            self.bullseye(v(s * 3.42, 3.32, -1.47), s * 0.6, 1.27 + s * 0.15);
        }

        // The stack and ricochet balls remain usable after the challenge.
        for i in 0..4 {
            for j in 0..4 - i {
                let x = -8.7 + (j as f32 + (i as f32 - 3.) * 0.5) * 1.22;
                self.add(Actor::new(CRATE, v(x, 0.46 + i as f32 * 0.91, -2.14)))
                    .body = DYNAMIC;
            }
        }
        for i in 0..5 {
            let a = self.add(Actor::new(
                SPHERE,
                v(
                    8.86 + (i % 3) as f32 * 1.3,
                    0.61,
                    -2.78 + (i / 3) as f32 * 1.55,
                ),
            ));
            a.size = ONE * 1.12;
            a.body = DYNAMIC;
            a.mat.rough = 0.07 + i as f32 * 0.21;
            a.mat.color = v(0.86, 0.46 + i as f32 * 0.09, 0.18 + i as f32 * 0.17);
        }
        for (x, z) in [(7.05, -1.98), (6.15, -3.25), (7.7, -3.45)] {
            self.add(Actor::new(BARREL, v(x, 0.66, z))).body = DYNAMIC;
        }
        self.range_station();
    }
}
