//! Scene records shared by the native runtime and WebAssembly game interface.
use crate::math::*;
use crate::terrain::*;
#[cfg(feature = "worlds")]
mod aurora;
#[cfg(feature = "worlds")]
mod courses;

pub mod kind {
    pub const BOX: u32 = 0;
    pub const SPHERE: u32 = 1;
    pub const CYLINDER: u32 = 2;
    pub const CONE: u32 = 3;
    pub const RING: u32 = 4;
    pub const BOULDER: u32 = 5;
    pub const SLAB: u32 = 6;
    pub const CLIFF: u32 = 7;
    pub const FIR: u32 = 8;
    pub const GATE: u32 = 9;
    pub const PYLON: u32 = 10;
    pub const CRATE: u32 = 11;
    pub const PLATFORM: u32 = 12;
    pub const CHARGE: u32 = 13;
    pub const LAMP: u32 = 14;
    pub const POINT: u32 = 15;
    pub const SPAWN: u32 = 16;
    pub const WIND: u32 = 17;
    pub const GRASS: u32 = 18;
    pub const FLOWERS: u32 = 19;
    pub const BEAM: u32 = 20;
    pub const STAIR: u32 = 21;
    pub const BARREL: u32 = 22;
    pub const CUSTOM: u32 = 100;
}
use kind::*;

pub const HIDDEN: u32 = 1;
pub const LOCKED: u32 = 2;
pub const NO_SHADOW: u32 = 4;
/// Centre a local scene capture on this actor and exclude it from the capture.
pub const PROBE_ANCHOR: u32 = 8;
/// Exclude part of a moving assembly from the reflection capture.
pub const PROBE_OMIT: u32 = 16;
/// Cast a soft near-ground shadow using the mesh bounds.
pub const CONTACT_SHADOW: u32 = 32;
/// Use a narrow contact patch with a local X axle (e.g. a tyre).
pub const ROLLER: u32 = 64;
/// Prefer this local light near the camera without multiplying its radiance.
pub const PRIORITY_LIGHT: u32 = 128;
/// A local -Z cone for a point emitter. size.x is the outer half-angle in degrees.
pub const SPOT_LIGHT: u32 = 256;
/// A rectangular emitter on a POINT actor. Local -Z emits light. The
/// X and Y sizes are the full panel dimensions in world metres.
pub const RECT_LIGHT: u32 = 512;
/// Forward dielectric shell. The material stores tint, roughness, opacity
/// and relative IOR. Range stores optical thickness in millimetres.
pub const GLASS: u32 = 1024;
/// This POINT light is absent from imported local irradiance maps.
/// Include its live diffuse term even on fully baked surfaces.
pub const UNBAKED_LIGHT: u32 = 2048;
pub const GHOST: u32 = 0;
pub const FIXED: u32 = 1;
pub const DYNAMIC: u32 = 2;
pub const STILL: u32 = 0;
pub const SPIN: u32 = 1;
pub const HOVER: u32 = 2;
pub const PATROL: u32 = 3;
pub const PICKUP: u32 = 4;
pub const PULSE: u32 = 5;
pub const LIFT: u32 = 6;
pub const SWITCH: u32 = 7;
pub const GOAL: u32 = 8;
/// A solid plate scored by contact with a player's thrown sphere.
pub const TARGET: u32 = 9;
pub const ACTOR_SIZE: usize = 32;
pub const WORLD_SIZE: usize = 40;
pub const CAMERA_SIZE: usize = 6;
pub const MAX_ACTORS: usize = 4096;
pub const MAX_LIGHTS: usize = 32;
/// Allow a margin for collider extents and cameras beyond the last world cell.
pub const PARTITION_LIMIT: f32 = 1_002_000.;
pub const SPLASH_COUNT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub color: V3,
    pub rough: f32,
    pub metal: f32,
    pub glow: f32,
    pub texture: i32,
}
impl Default for Surface {
    fn default() -> Self {
        Self {
            color: v(0.82, 0.83, 0.85),
            rough: 0.48,
            metal: 0.,
            glow: 0.,
            texture: -1,
        }
    }
}
/// World-projected finishes use negative layer numbers and require no image files.
/// A renderer built without `finishes` uses each actor's plain base material.
pub mod finish {
    pub const PLASTER: i32 = -2;
    pub const LIMESTONE: i32 = -3;
    pub const PATINA: i32 = -4;
    pub const SANDSTONE: i32 = -5;
    /// Sample the mounted tiled texture using the mesh's primary UVs.
    pub const STREAMED: i32 = -6;
    /// Select a zero-based SCTILE v2 material on this actor.
    #[cfg(feature = "material_tiles")]
    pub fn streamed(index: u32) -> Option<i32> {
        (index < crate::texture_stream::MAX_MATERIALS).then(|| STREAMED - index as i32)
    }
    #[cfg(feature = "material_tiles")]
    pub const MIN_TEXTURE: i32 = STREAMED + 1 - crate::texture_stream::MAX_MATERIALS as i32;
    #[cfg(not(feature = "material_tiles"))]
    pub const MIN_TEXTURE: i32 = STREAMED;
}
impl Surface {
    pub fn texture(texture: i32) -> Self {
        Self {
            texture,
            color: ONE,
            rough: 0.81,
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    pub id: u32,
    pub kind: u32,
    pub flags: u32,
    pub pos: V3,
    pub rot: V3,
    pub size: V3,
    pub mat: Surface,
    pub body: u32,
    pub mass: f32,
    pub bounce: f32,
    pub friction: f32,
    pub action: u32,
    pub speed: f32,
    pub amplitude: f32,
    pub phase: f32,
    pub range: f32,
    pub link: u32,
    pub axis: V3,
    pub group: u32,
    pub shape: u32,
}
impl Actor {
    pub fn new(kind: u32, pos: V3) -> Self {
        let mut a = Self {
            id: 0,
            kind,
            flags: 0,
            pos,
            rot: ZERO,
            size: ONE,
            mat: Surface::default(),
            body: FIXED,
            mass: 1.,
            bounce: 0.24,
            friction: 0.63,
            action: STILL,
            speed: 1.,
            amplitude: 1.,
            phase: 0.,
            range: 6.,
            link: 0,
            axis: Y,
            group: 0,
            shape: 0,
        };
        match kind {
            SPHERE => {
                a.mat.metal = 0.76;
                a.mat.rough = 0.19;
                a.bounce = 0.68;
            }
            BOULDER | SLAB | CLIFF => {
                a.mat = Surface::texture(0);
                a.size = match kind {
                    SLAB => v(1.7, 0.91, 2.1),
                    CLIFF => v(39., 12., 9.),
                    _ => v(2.6, 1.8, 3.),
                };
            }
            FIR => {
                a.size = v(3.4, 11., 3.4);
                a.mat.color = ONE;
            }
            GATE => {
                a.size = ONE * 18.;
                a.mat.color = v(0.88, 0.36, 0.085);
                a.mat.metal = 0.55;
                a.mat.glow = 3.5;
            }
            PYLON => {
                a.size = ONE * 4.;
                a.mat.color = v(0.95, 0.33, 0.04);
                a.mat.glow = 3.;
            }
            CRATE => {
                a.mat.color = v(0.83, 0.36, 0.055);
                a.mat.metal = 0.25;
                a.size = v(1.2, 0.9, 1.);
                a.mass = 4.;
            }
            PLATFORM => {
                a.mat.color = v(0.43, 0.47, 0.51);
                a.mat.metal = 0.63;
                a.size = v(4., 0.46, 4.);
            }
            CHARGE => {
                a.mat.color = v(0.19, 0.94, 1.);
                a.mat.glow = 4.;
                a.action = PICKUP;
                a.body = GHOST;
                a.amplitude = 0.16;
                a.range = 1.6;
                a.size = ONE * 0.68;
            }
            LAMP => {
                a.mat.color = v(1., 0.7, 0.34);
                a.mat.glow = 4.;
                a.range = 7.;
                a.size = ONE * 2.;
            }
            POINT => {
                a.mat.color = v(1., 0.72, 0.44);
                a.mat.glow = 8.;
                a.range = 5.;
                a.body = GHOST;
            }
            SPAWN => {
                a.body = GHOST;
                a.flags |= NO_SHADOW;
            }
            WIND => {
                a.size = ONE * 5.;
                a.mat.color = v(1., 0.39, 0.06);
                a.body = GHOST;
            }
            GRASS | FLOWERS => {
                a.size = ONE;
                a.body = GHOST;
                a.mat.color = ONE;
            }
            BEAM => {
                a.mat.color = v(0.96, 0.41, 0.043);
                a.size = v(0.3, 4., 0.3);
                a.mat.metal = 0.62;
            }
            STAIR => {
                a.mat.color = v(0.43, 0.45, 0.46);
                a.size = v(3., 1.4, 2.8);
            }
            BARREL => {
                a.mat.color = v(0.78, 0.25, 0.063);
                a.size = v(0.85, 1.2, 0.85);
                a.mat.metal = 0.42;
            }
            _ => {}
        }
        a
    }
    pub fn is_visible(&self) -> bool {
        self.flags & HIDDEN == 0
    }
    pub fn encode(&self) -> [f32; ACTOR_SIZE] {
        let mut s = [0.; ACTOR_SIZE];
        s[0] = self.id as f32;
        s[1] = self.kind as f32;
        s[2] = self.flags as f32;
        s[3..6].copy_from_slice(&self.pos.array());
        s[6..9].copy_from_slice(&self.rot.array());
        s[9..12].copy_from_slice(&self.size.array());
        s[12..15].copy_from_slice(&self.mat.color.array());
        s[15] = self.mat.rough;
        s[16] = self.mat.metal;
        s[17] = self.mat.glow;
        s[18] = self.mat.texture as f32;
        s[19] = self.body as f32;
        s[20] = self.mass;
        s[21] = self.bounce;
        s[22] = self.friction;
        s[23] = self.action as f32;
        s[24] = self.speed;
        s[25] = self.amplitude;
        s[26] = self.phase;
        s[27] = self.range;
        s[28] = self.link as f32;
        // An axis index keeps editable behavior records compact.
        s[29] = if self.axis.x.abs() > 0.5 {
            0.
        } else if self.axis.z.abs() > 0.5 {
            2.
        } else {
            1.
        };
        s[30] = self.group as f32;
        s[31] = self.shape as f32;
        s
    }
    pub fn decode(s: &[f32]) -> Option<Self> {
        if s.len() < ACTOR_SIZE || !s[..ACTOR_SIZE].iter().all(|n| n.is_finite()) {
            return None;
        }
        let id = s[0] as u32;
        let kind = s[1] as u32;
        let flags = s[2] as u32;
        if s[0] != id as f32
            || s[1] != kind as f32
            || (flags & RECT_LIGHT != 0 && (kind != POINT || flags & SPOT_LIGHT != 0))
            || (flags & GLASS != 0
                && (matches!(kind, POINT | SPAWN)
                    || !(1.0..=2.5).contains(&s[17])
                    || !(0.05..=500.).contains(&s[27])))
            || !(1..=60000).contains(&id)
            || !(kind <= BARREL || (CUSTOM..CUSTOM + 256).contains(&kind))
        {
            return None;
        }
        Some(Self {
            id,
            kind,
            flags,
            pos: V3::from(&s[3..]).min(ONE * 5000.).max(ONE * (-5000.)),
            rot: V3::from(&s[6..]).min(ONE * 36000.).max(ONE * (-36000.)),
            size: V3::from(&s[9..]).max(ONE * 0.005).min(ONE * 1000.),
            mat: Surface {
                color: V3::from(&s[12..]).min(ONE * 2.).max(ZERO),
                rough: s[15].clamp(0.025, 1.),
                metal: saturate(s[16]),
                glow: s[17].clamp(0., 250.),
                texture: (s[18] as i32).clamp(finish::MIN_TEXTURE, 6),
            },
            body: (s[19] as u32).min(DYNAMIC),
            mass: s[20].clamp(0.01, 10000.),
            bounce: saturate(s[21]),
            friction: s[22].clamp(0., 2.),
            action: (s[23] as u32).min(TARGET),
            speed: s[24].clamp(-100., 100.),
            amplitude: s[25].clamp(-250., 250.),
            phase: s[26].clamp(-3600., 3600.),
            range: s[27].clamp(0.05, 500.),
            link: s[28] as u32,
            axis: match s[29] as u32 {
                0 => X,
                2 => Z,
                _ => Y,
            },
            group: s[30] as u32,
            shape: (s[31] as u32).min(2),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub pos: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}
impl Camera {
    pub fn new(pos: V3, target: V3, fov: f32) -> Self {
        let d = (target - pos).norm();
        Self {
            pos,
            yaw: d.x.atan2(-d.z),
            pitch: d.y.asin(),
            fov,
        }
    }
    pub fn axes(&self) -> [V3; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let right = v(cy, 0., sy);
        let back = v(-sy * cp, -sp, cy * cp);
        [right, back.cross(right), back]
    }
    pub fn matrices(&self, aspect: f32, jitter: [f32; 2]) -> (M4, M4) {
        let [right, up, back] = self.axes();
        let (proj, inv) = M4::perspective(self.fov.to_radians(), aspect, 0.115, 4150., jitter);
        (
            proj * M4::view(self.pos, right, up, back),
            M4::basis(right, up, back, self.pos) * inv,
        )
    }
    pub fn ray(&self, x: f32, y: f32, aspect: f32) -> V3 {
        let [right, up, back] = self.axes();
        let slope = (self.fov.to_radians() * 0.5).tan();
        (right * (x * slope * aspect) + up * (y * slope) - back).norm()
    }
    pub fn encode(self) -> [f32; CAMERA_SIZE] {
        [
            self.pos.x, self.pos.y, self.pos.z, self.yaw, self.pitch, self.fov,
        ]
    }
    pub fn decode(s: &[f32]) -> Self {
        let limit = if cfg!(feature = "partition") {
            PARTITION_LIMIT
        } else {
            6000.
        };
        Self {
            pos: V3::from(s).max(ONE * (-limit)).min(ONE * limit),
            yaw: s[3] % TAU,
            pitch: s[4].clamp(-1.567, 1.567),
            fov: s[5].clamp(15., 110.),
        }
    }
}
/// World, simulation, and rendering parameters in the level descriptor.
pub mod field {
    pub const TERRAIN: usize = 0;
    pub const SEED: usize = 1;
    pub const SUN_AZ: usize = 2;
    pub const SUN_EL: usize = 3;
    pub const SUN_POWER: usize = 4;
    pub const SKY: usize = 5;
    pub const AMBIENT: usize = 6;
    pub const FOG: usize = 7;
    pub const FOG_HEIGHT: usize = 8;
    pub const WATER: usize = 9;
    pub const WAVES: usize = 10;
    pub const WIND: usize = 11;
    pub const EXPOSURE: usize = 12;
    pub const CONTRAST: usize = 13;
    pub const SATURATION: usize = 14;
    pub const BLOOM: usize = 15;
    pub const VIGNETTE: usize = 16;
    pub const AO: usize = 17;
    pub const BOUNCE: usize = 18;
    pub const SHAFTS: usize = 19;
    pub const FOREST: usize = 20;
    pub const MEADOW: usize = 21;
    pub const SCREE: usize = 22;
    pub const SNOW: usize = 23;
    pub const GRAVITY: usize = 24;
    pub const WALK: usize = 25;
    pub const JUMP: usize = 26;
    pub const FLY: usize = 27;
    pub const HAZE: usize = 28;
    pub const SUN_WARMTH: usize = 29;
    pub const CLOUDS: usize = 30;
    pub const SHARPEN: usize = 31;
    pub const WATER_RED: usize = 32;
    pub const WATER_GREEN: usize = 33;
    pub const WATER_BLUE: usize = 34;
    pub const FOCUS: usize = 35;
    pub const APERTURE: usize = 36;
    pub const MIST: usize = 37;
    pub const WATER_ON: usize = 38;
    pub const MOTES: usize = 39;
}
pub type Settings = [f32; WORLD_SIZE];
pub fn defaults(kind: u32) -> Settings {
    use field::*;
    let mut s: Settings = [
        kind as f32,
        0.,
        42.,
        15.,
        7.6,
        0.,
        1.,
        0.0039,
        59.,
        0.,
        0.64,
        0.71,
        -0.23,
        1.11,
        1.095,
        0.25,
        0.27,
        1.18,
        0.87,
        0.28,
        1.28,
        1.,
        1.,
        127.,
        16.,
        4.7,
        6.6,
        0.,
        0.85,
        0.95,
        1.,
        0.31,
        0.045,
        0.32,
        0.37,
        26.,
        0.,
        0.54,
        1.,
        0.68,
    ];
    if kind != ALPINE {
        s[FOREST] = 0.;
        s[MEADOW] = 0.;
        s[WATER_ON] = 0.;
        s[SNOW] = 2000.;
        s[MIST] = 0.;
        s[SKY] = 1.;
        s[SUN_EL] = 38.;
        s[SUN_AZ] = -64.;
        s[SUN_WARMTH] = 0.5;
        s[FOG] = 0.003;
        s[SUN_POWER] = 5.6;
        s[AMBIENT] = 0.9;
    }
    if kind >= STAGE {
        s[SCREE] = 0.;
        s[MOTES] = 0.;
        s[FOG] = 0.001;
        s[CLOUDS] = 0.35;
    }
    s
}
pub fn sunlight(s: &Settings) -> V3 {
    let (a, b) = s[field::SUN_AZ].to_radians().sin_cos();
    let (c, d) = s[field::SUN_EL].to_radians().sin_cos();
    v(d * a, c, -d * b)
}

pub struct Scene {
    /// Example selection is independent of the underlying terrain type.
    pub preset: Option<u32>,
    pub settings: Settings,
    pub camera: Camera,
    pub actors: Vec<Actor>,
    pub ground: Ground,
}
#[derive(Clone, Copy)]
pub struct Scatter {
    pub kind: u32,
    pub pos: V3,
    pub size: V3,
    pub rot: Quat,
    pub mat: Surface,
}

impl Scene {
    /// Start with a bare procedural landscape, without example-game actors.
    pub fn blank(terrain: u32, seed: u16) -> Self {
        let terrain = terrain.min(VOID);
        #[cfg(not(feature = "terrain"))]
        let terrain = if terrain == VOID { VOID } else { STAGE };
        let mut settings = defaults(terrain);
        settings[field::SEED] = seed as f32;
        Self {
            preset: None,
            settings,
            ground: Ground::new(terrain, seed.into()),
            camera: Camera::new(v(0., 2.8, 9.), Y, 58.),
            actors: vec![],
        }
    }
    /// Spawn a validated actor. Zero selects the next free positive ID.
    pub fn spawn(&mut self, mut actor: Actor) -> Result<u32, String> {
        if self.actors.len() >= MAX_ACTORS {
            return Err("Actor limit reached".into());
        }
        if actor.id == 0 {
            let mut id = self.actors.len() as u32 + 1;
            while self.actors.iter().any(|a| a.id == id) {
                id += 1;
            }
            actor.id = id;
        } else if self.actors.iter().any(|a| a.id == actor.id) {
            return Err("Duplicate actor ID".into());
        }
        let actor = Actor::decode(&actor.encode()).ok_or("Invalid actor")?;
        self.actors.push(actor);
        Ok(actor.id)
    }
}

#[cfg(not(feature = "worlds"))]
impl Scene {
    /// A boot scene for applications that supply their own content. The
    /// host can populate it or replace it with a serialized level.
    pub fn new(_kind: u32) -> Self {
        Self::blank(STAGE, 0)
    }
}
#[cfg(feature = "worlds")]
impl Scene {
    pub fn new(kind: u32) -> Self {
        let base = if kind == 4 { ALPINE } else { kind };
        let mut settings = defaults(base);
        if kind == 4 {
            settings[field::SEED] = Self::FLIGHT_SEED as f32;
        }
        let ground = Ground::new(base, settings[field::SEED] as u32);
        let mut result = Self {
            preset: Some(kind),
            camera: Camera::new(v(7., 5.4, 10.), Y, 52.),
            actors: Vec::new(),
            ground,
            settings,
        };
        match kind {
            ALPINE => result.relay(),
            BADLANDS => result.canyon(),
            STAGE => result.playground(),
            4 => result.aurora(),
            _ => {}
        }
        result
    }
    fn add(&mut self, mut a: Actor) -> &mut Actor {
        a.id = self.actors.len() as u32 + 1;
        self.actors.push(a);
        self.actors.last_mut().unwrap()
    }
    fn planted(&self, kind: u32, x: f32, z: f32, offset: f32) -> Actor {
        Actor::new(kind, v(x, self.ground.height(x, z) + offset, z))
    }
    fn relay(&mut self) {
        let eye = v(1.4, self.ground.height(1.4, 17.4) + 2.22, 17.4);
        self.camera = Camera::new(eye, v(0.33, 6.0, -13.), 55.);
        let gate = self.add(Actor::new(GATE, v(-4.75, 7.36, -14.5)));
        gate.rot = v(-4., 23., -6.);
        gate.size = ONE * 19.6;
        gate.action = GOAL;
        gate.range = 3.8;
        let tower = self.add(self.planted(PYLON, 5.1, 5.7, -0.36));
        tower.rot.y = -24.;
        tower.size = ONE * 4.85;
        let tower = self.add(Actor::new(PYLON, v(-14.65, -0.25, -10.7)));
        tower.size = ONE * 6.2;
        tower.rot.y = 27.;
        let flag = self.add(self.planted(WIND, -5.7, 5.1, -0.14));
        flag.size = ONE * 3.4;
        for (x, z, h, turn) in [
            (-21., -4., 10., 46.),
            (-33., -29., 14., 46.),
            (-49., -65., 25., 19.),
            (35., -23., 17., -53.),
            (48., -63., 26., -32.),
            (68., -98., 31., 6.),
            (-24., 20., 17., 122.),
            (29., 24., 15., -99.),
        ] {
            let a = self.add(Actor::new(CLIFF, v(x, h * 0.22, z)));
            a.size = v(h * 2.7, h, h * 0.93);
            a.rot = v(-9., turn, if z < -35. { -13. } else { 14. });
            a.mat = Surface::texture(4);
            a.mat.color = v(0.81, 0.84, 0.86);
        }
        for (x, z, h, w, turn) in [
            (-7.3, 10.1, 3.8, 5.1, 28.),
            (7.45, 10.8, 2.25, 4.3, 41.),
            (4.6, 13.7, 1.15, 2.1, 83.),
            (-3.82, 6.1, 1.15, 2.2, -16.),
            (-3.3, 13.5, 1.32, 2.5, 56.),
            (-12.2, -11., 4.6, 7.2, 63.),
            (3.45, -16., 4.7, 6.1, 83.),
            (5.1, -15.5, 2.8, 4.6, 53.),
            (2.1, -10., 1.5, 2.6, -21.),
            (7.4, 4., 1.76, 3.55, 32.),
            (-9.5, 2.8, 3.5, 4.4, 38.),
            (12., -8., 3.3, 7.3, 53.),
        ] {
            let floor = self.ground.height(x, z).max(-0.63);
            let a = self.add(Actor::new(BOULDER, v(x, floor + 0.07 * h, z)));
            a.size = v(w, h, w * 0.82);
            a.rot = v(-13., turn, 5.);
            a.mat = Surface::texture(4);
            a.mat.color = ONE * 0.76;
        }
        for (x, z, h) in [
            (-9., 5., 12.6),
            (-11., 7., 16.),
            (-7.8, 1.6, 8.2),
            (9.5, 8., 14.1),
            (12., 3., 15.4),
            (14.6, 2., 12.5),
            (-12.4, 12., 11.1),
        ] {
            let a = self.add(self.planted(FIR, x, z, -0.35));
            a.size = v(h * 0.32, h, h * 0.32);
            a.rot.y = h * 91.;
        }
        for i in 0..7 {
            let t = i as f32;
            let a = self.add(Actor::new(
                PLATFORM,
                v(
                    -1.7 - t * 0.54,
                    0.10 + 0.025 * (1.9 * t).sin(),
                    4.4 - 2.63 * t,
                ),
            ));
            a.size = v(2.55, 0.49, 2.55);
            a.rot.y = 10.6;
            a.mat.color = v(0.405, 0.423, 0.435);
        }
        for (x, z, yaw) in [(3.77, 7.3, -17.), (4.94, 7.93, 32.), (3.15, 8.6, 7.)] {
            let a = self.add(self.planted(CRATE, x, z, 0.5));
            a.rot.y = yaw;
            a.body = DYNAMIC;
        }
        for (x, z, y) in [(-1., 6.3, 1.27), (-2.87, -1.7, 1.53), (-4.55, -9.6, 1.42)] {
            let a = self.add(Actor::new(CHARGE, v(x, y, z)));
            a.phase = z;
        }
        let spawn = self.add(self.planted(SPAWN, 1.35, 16.3, 0.));
        spawn.rot.y = 8.;
    }
}
