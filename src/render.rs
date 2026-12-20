//! Deferred HDR renderer and pass scheduling.
use crate::gpu::{self, Frame, Light};
use crate::math::*;
use crate::scene::{
    field::*,
    kind::{CHARGE, GATE, LAMP, POINT, PYLON},
    sunlight, Actor, Camera, Scene, Settings, MAX_LIGHTS, PULSE,
};
use crate::visibility::{List, View, Visibility};

#[cfg(feature = "surface_cache")]
pub mod cache;
#[cfg(feature = "reflection_maps")]
pub mod captures;
#[cfg(feature = "contact_shadows")]
pub mod contact;
#[cfg(feature = "exposure")]
pub mod exposure;
#[cfg(feature = "horizon_ao")]
pub mod horizon;
pub(crate) mod lights;
#[cfg(feature = "probes")]
pub mod probes;
#[cfg(feature = "rect_lights")]
mod rect;
#[cfg(any(feature = "taa", feature = "exposure", feature = "surface_cache"))]
pub(crate) mod temporal;
#[cfg(feature = "texture_stream")]
pub(crate) mod tiles;

const GEOMETRY: u32 = 1;
const SHADOW: u32 = 2;
const LIGHTING: u32 = 3;
const INDIRECT: u32 = 4;
const SCATTER: u32 = 5;
const COMPOSE: u32 = 6;
const TEMPORAL: u32 = 7;
const BLUR: u32 = 8;
const PRESENT: u32 = 9;
const TERRAIN_PASS: u32 = 10;
const SOLID_PASS: u32 = 11;
const PLANT_PASS: u32 = 12;
const PARTICLES: u32 = 13;
#[cfg(feature = "transmission")]
const TRANSMISSION: u32 = 15;
#[cfg(feature = "exposure")]
const METER: u32 = 16;
#[cfg(feature = "exposure")]
const ADAPT: u32 = 17;

macro_rules! shader {
    ($file:literal) => {
        include_str!(concat!(env!("OUT_DIR"), "/", $file))
    };
}

fn setup_programs() {
    let common = shader!("frame.glsl");
    #[cfg(feature = "canopy")]
    let common_canopy = [common, "\n", shader!("canopy.glsl"), "\n"].concat();
    #[cfg(feature = "canopy")]
    let common = common_canopy.as_str();
    #[cfg(feature = "weather")]
    let common_weather = [common, "\n", shader!("weather.glsl"), "\n"].concat();
    #[cfg(feature = "weather")]
    let common = common_weather.as_str();
    let sky = [
        #[cfg(feature = "storm_sky")]
        shader!("storm_sky.glsl"),
        #[cfg(feature = "worlds")]
        shader!("aurora.glsl"),
        "\n",
        #[cfg(feature = "shadow_pages")]
        shader!("shadow_pages.glsl"),
        #[cfg(feature = "swell")]
        shader!("swell.glsl"),
        shader!("environment.glsl"),
        #[cfg(feature = "radiance")]
        shader!("radiance.glsl"),
    ]
    .concat();
    let environment = sky.as_str();
    #[cfg(feature = "probes")]
    let probenv = [environment, "\n", shader!("probe.glsl")].concat();
    #[cfg(feature = "probes")]
    let lighting = probenv.as_str();
    #[cfg(not(feature = "probes"))]
    let lighting = environment;
    #[cfg(feature = "material_layers")]
    let layer_light = [lighting, "\n", shader!("layer_light.glsl"), "\n"].concat();
    #[cfg(feature = "material_layers")]
    let lighting = layer_light.as_str();
    #[cfg(feature = "reflection_maps")]
    let captured = [lighting, "\n", shader!("captures.glsl"), "\n"].concat();
    #[cfg(feature = "reflection_maps")]
    let lighting = captured.as_str();
    #[cfg(feature = "contact_shadows")]
    let contactenv = [lighting, "\n", shader!("contact.glsl")].concat();
    #[cfg(feature = "contact_shadows")]
    let lighting = contactenv.as_str();
    let compose = lighting;
    #[cfg(feature = "transmission")]
    gpu::program(
        TRANSMISSION,
        &["#define SOLID_ONLY\n", common, shader!("mesh.vert")].concat(),
        &[common, compose, shader!("glass.frag")].concat(),
    );
    #[cfg(feature = "ocean")]
    let coastal = [
        compose,
        "\n",
        #[cfg(feature = "swell")]
        shader!("swell_water.glsl"),
        shader!("ocean.glsl"),
        "\n",
    ]
    .concat();
    #[cfg(feature = "ocean")]
    let compose = coastal.as_str();
    let screen = [common, shader!("screen.vert")].concat();
    #[cfg(feature = "particles")]
    gpu::program(
        PARTICLES,
        &[common, shader!("particles.vert")].concat(),
        &[common, shader!("particles.frag")].concat(),
    );
    #[cfg(feature = "probes")]
    gpu::program(
        probes::PROGRAM,
        &[common, shader!("probe.vert")].concat(),
        &[common, shader!("probe.frag")].concat(),
    );
    let mesh = shader!("mesh.vert");
    let material = shader!("geometry.frag");
    #[cfg(feature = "stellar")]
    let photovoltaic = [shader!("solar_cells.glsl"), "\n", material].concat();
    #[cfg(feature = "stellar")]
    let material = photovoltaic.as_str();
    #[cfg(feature = "surfaces")]
    let surfaced = [shader!("surfaces.glsl"), "\n", material].concat();
    #[cfg(feature = "surfaces")]
    let material = surfaced.as_str();
    #[cfg(feature = "material_layers")]
    let layered = [shader!("layer_geometry.glsl"), "\n", material].concat();
    #[cfg(feature = "material_layers")]
    let material = layered.as_str();
    #[cfg(feature = "coatings")]
    let coated = [shader!("coatings.glsl"), "\n", material].concat();
    #[cfg(feature = "coatings")]
    let material = coated.as_str();
    let geometry = |id, variant: &str| {
        gpu::program(
            id,
            &[variant, common, mesh].concat(),
            &[variant, common, material].concat(),
        );
    };
    #[cfg(feature = "water")]
    geometry(GEOMETRY, "#define MIRROR_PASS\n");
    #[cfg(feature = "terrain")]
    geometry(TERRAIN_PASS, "#define LAND_ONLY\n");
    geometry(SOLID_PASS, "#define SOLID_ONLY\n");
    #[cfg(feature = "flora")]
    geometry(PLANT_PASS, "#define PLANT_ONLY\n");
    #[cfg(feature = "shadows")]
    gpu::program(
        SHADOW,
        &["#define SHADOW_PASS\n", common, mesh].concat(),
        &[common, shader!("shadow.frag")].concat(),
    );
    #[cfg(feature = "rect_lights")]
    let panel_source = [lighting, "\n", shader!("rect_lights.glsl"), "\n"].concat();
    #[cfg(feature = "rect_lights")]
    let lighting = panel_source.as_str();
    #[cfg(feature = "stellar")]
    let stellar_light = [lighting, "\n", shader!("stellar.glsl"), "\n"].concat();
    #[cfg(feature = "stellar")]
    let lighting = stellar_light.as_str();
    #[cfg(feature = "satellite")]
    let moon_light = [lighting, "\n", shader!("satellite.glsl"), "\n"].concat();
    #[cfg(feature = "satellite")]
    let lighting = moon_light.as_str();
    #[cfg(feature = "surface_cache")]
    let field = shader!("card_grid.glsl");
    #[cfg(feature = "card_occluders")]
    let field_extra = [
        field,
        shader!("card_occluders.glsl"),
        shader!("card_irradiance.glsl"),
    ]
    .join("\n");
    #[cfg(feature = "card_occluders")]
    let field = field_extra.as_str();
    #[cfg(all(feature = "surface_cache", not(feature = "card_occluders")))]
    let direct = [field, "\n", shader!("card_irradiance.glsl")].concat();
    #[cfg(all(feature = "surface_cache", not(feature = "card_occluders")))]
    let direct = direct.as_str();
    #[cfg(feature = "card_occluders")]
    let direct = field;
    #[cfg(feature = "surface_cache")]
    let trace = [field, "\n", shader!("card_trace.glsl"), "\n"].concat();
    #[cfg(feature = "card_guides")]
    let gather = [trace.as_str(), shader!("card_guides.glsl"), "\n"].concat();
    #[cfg(feature = "card_guides")]
    let gather = gather.as_str();
    #[cfg(all(feature = "surface_cache", not(feature = "card_guides")))]
    let gather = trace.as_str();
    #[cfg(feature = "adaptive_probes")]
    let extra_probes = shader!("adaptive_probes.glsl");
    #[cfg(all(feature = "indirect", not(feature = "adaptive_probes")))]
    let extra_probes = "";
    #[cfg(feature = "adaptive_probes")]
    let adaptive_gather = [gather, "\n", extra_probes].concat();
    #[cfg(feature = "adaptive_probes")]
    let gather = adaptive_gather.as_str();
    #[cfg(feature = "adaptive_probes")]
    let adaptive_field = [field, "\n", extra_probes].concat();
    #[cfg(feature = "adaptive_probes")]
    let field = adaptive_field.as_str();
    #[cfg(feature = "horizon_ao")]
    let horizon_light = [lighting, "\n", shader!("horizon_filter.glsl"), "\n"].concat();
    #[cfg(feature = "horizon_ao")]
    let lighting = horizon_light.as_str();
    #[cfg(feature = "horizon_ao")]
    let horizon_compose = [compose, "\n", shader!("horizon_filter.glsl"), "\n"].concat();
    #[cfg(feature = "horizon_ao")]
    let compose = horizon_compose.as_str();
    for (id, extra, src) in [
        #[cfg(feature = "horizon_ao")]
        (horizon::PASS, "", shader!("horizon_ao.frag")),
        #[cfg(feature = "surface_cache")]
        (cache::RELIGHT, direct, shader!("card_light.frag")),
        #[cfg(feature = "radiosity")]
        (cache::radiosity::PASS, gather, shader!("radiosity.frag")),
        #[cfg(feature = "surface_cache")]
        (cache::TRACE, gather, shader!("screen_probe.frag")),
        #[cfg(feature = "surface_cache")]
        (cache::INSPECT, field, shader!("card_view.frag")),
        #[cfg(feature = "surface_cache")]
        (cache::FILTER, extra_probes, shader!("probe_filter.frag")),
        #[cfg(all(feature = "surface_cache", feature = "reflections"))]
        (cache::REFLECT, trace.as_str(), shader!("world_gloss.frag")),
        (LIGHTING, lighting, shader!("lighting.frag")),
        #[cfg(feature = "indirect")]
        (INDIRECT, extra_probes, shader!("indirect.frag")),
        #[cfg(feature = "volumetrics")]
        (SCATTER, environment, shader!("scatter.frag")),
        (COMPOSE, compose, shader!("composite.frag")),
        #[cfg(feature = "taa")]
        (TEMPORAL, "", shader!("temporal.frag")),
        #[cfg(feature = "bloom")]
        (BLUR, "", shader!("bloom.frag")),
        (PRESENT, "", shader!("present.frag")),
        #[cfg(feature = "exposure")]
        (METER, "", shader!("meter.frag")),
        #[cfg(feature = "exposure")]
        (ADAPT, "", shader!("adapt.frag")),
    ] {
        gpu::program(id, &screen, &[common, extra, src].concat());
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub width: u32,
    pub height: u32,
    pub quality: u32,
    pub debug: u32,
    pub selected: u32,
    pub grid: bool,
    pub taa: bool,
    pub cursor: [f32; 4],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            quality: 1,
            debug: 0,
            selected: 0,
            grid: false,
            taa: true,
            cursor: [0.; 4],
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub draws: u32,
    pub triangles: u32,
    pub visible: u32,
    pub objects: u32,
    pub main_triangles: u32,
    pub passes: u32,
    pub width: u32,
    pub height: u32,
}
/// Immutable scene data submitted once per rendered frame. Empty transform
/// and visibility slices leave the authored actor poses intact.
pub struct RenderInput<'a> {
    pub settings: &'a Settings,
    pub actors: &'a [Actor],
    pub camera: &'a Camera,
    pub time: f32,
    pub transforms: &'a [(V3, Quat)],
    pub hidden: &'a [bool],
    pub options: Options,
}

pub struct Renderer {
    pub visibility: Visibility,
    /// Optional linear multipliers for sky light and directional light.
    #[cfg(feature = "surfaces")]
    pub illumination: Option<[V3; 2]>,
    #[cfg(feature = "weather")]
    pub weather: crate::weather::Weather,
    #[cfg(feature = "probes")]
    pub probe: probes::Capture,
    #[cfg(feature = "reflection_maps")]
    pub(crate) captures: captures::Uniforms,
    #[cfg(feature = "surface_cache")]
    pub(crate) cache: cache::State,
    #[cfg(feature = "horizon_ao")]
    pub(super) horizon: Option<horizon::HorizonAO>,
    #[cfg(feature = "exposure")]
    pub exposure: exposure::Config,
    #[cfg(feature = "exposure")]
    metering: exposure::History,
    #[cfg(feature = "stellar")]
    pub(crate) stellar: [[f32; 4]; 3],
    #[cfg(feature = "satellite")]
    pub(crate) satellite: [f32; 4],
    #[cfg(feature = "swell")]
    pub(crate) swell: Option<(crate::swell::Swell, f32, [f32; 3])>,
    #[cfg(feature = "buoyancy")]
    pub(crate) wake: [[u32; 4]; 2],
    #[cfg(feature = "canopy")]
    pub(crate) canopy: [f32; 4],
    #[cfg(feature = "aerial")]
    pub(crate) aerial: [[f32; 4]; 2],
    #[cfg(feature = "tiled_lights")]
    pub(crate) grid: lights::grid::Grid,
    #[cfg(feature = "rect_lights")]
    pub rect: rect::Atlas,
    #[cfg(feature = "contact_shadows")]
    pub contacts_enabled: bool,
    #[cfg(feature = "contact_shadows")]
    pub(crate) contact: contact::State,
    #[cfg(feature = "texture_stream")]
    tiles: tiles::State,
    #[cfg(feature = "radiance")]
    pub radiance: crate::radiance::Field,
    #[cfg(feature = "shadow_pages")]
    pub pages: crate::shadow_pages::ShadowPages,
    #[cfg(feature = "shadow_pages")]
    pub pages_enabled: bool,
    #[cfg(feature = "upscale")]
    scale: u32,
    #[cfg(feature = "upscale")]
    pub display: [u32; 2],
    #[cfg(feature = "upscale")]
    pub motion: crate::motion::History,
    #[cfg(all(
        any(feature = "taa", feature = "exposure", feature = "surface_cache"),
        not(feature = "upscale")
    ))]
    view: temporal::ViewHistory,
    #[cfg(feature = "taa")]
    sequence: temporal::Sequence,
    pub aurora: bool,
    #[cfg(feature = "wildlife")]
    flock: Option<crate::animation::Flock>,
    prev: M4,
    pub size: [u32; 3],
    pub stats: Stats,
    pub reset: bool,
    pub invalidate_sun: bool,
    index: u32,
    last_shadow: [M4; 2],
    last_update: [u32; 2],
    mirror_pose: [f32; 6],
    mirror_frame: u32,
    mirror_valid: bool,
    #[cfg(feature = "storm_sky")]
    mirror_lightning: u32,
    splashes: [[f32; 4]; crate::scene::SPLASH_COUNT],
    splash_count: usize,
}
fn sun_camera(eye: V3, sun: V3, r: f32, depth: f32, res: f32) -> M4 {
    let right = (if sun.y.abs() > 0.998 { Z } else { Y }).cross(sun).norm();
    let up = sun.cross(right);
    // Move the projection in integral blocks of texels. The depth map is
    // independent of the view camera while its coverage still fits.
    let texel = 2. * r / res * (res / 16.).round();
    let snap = |x: f32, unit: f32| (x / unit).round() * unit;
    let center = right * snap(right.dot(eye), texel)
        + up * snap(up.dot(eye), texel)
        + sun * snap(sun.dot(eye), r * 0.5);
    M4::ortho(r, depth) * M4::view(center, right, up, sun)
}
#[cfg(test)]
fn local_lights<'a>(
    frame: &mut Frame,
    actors: &'a [Actor],
    transforms: &[(V3, Quat)],
    hidden: &[bool],
    time: f32,
    streamed: impl Iterator<Item = &'a Actor>,
) {
    collect_lights(
        frame,
        actors,
        transforms,
        hidden,
        time,
        streamed.map(|a| (0, a)),
        #[cfg(feature = "tiled_lights")]
        None,
    );
}

fn collect_lights<'a>(
    frame: &mut Frame,
    actors: &'a [Actor],
    transforms: &[(V3, Quat)],
    hidden: &[bool],
    time: f32,
    streamed: impl Iterator<Item = (u32, &'a Actor)>,
    #[cfg(feature = "tiled_lights")] mut grid: Option<&mut lights::grid::Grid>,
) {
    // Fixed-capacity min heap keyed by projected influence. A level may
    // have thousands of emissive pieces. Prioritize actual nearby lights
    // without sorting or allocating the whole scene for each view.
    let mut count = 0;
    let eye = V3::from(&frame.eye);
    let mut weights = [0.; MAX_LIGHTS];
    // Published stream poses are independent of gameplay transform slots.
    let transforms = &transforms[..transforms.len().min(actors.len())];
    let hidden = &hidden[..hidden.len().min(actors.len())];
    #[cfg(feature = "tiled_lights")]
    if let Some(g) = grid.as_deref_mut() {
        g.begin();
    }
    for (i, (_scope, a)) in actors.iter().map(|a| (0, a)).chain(streamed).enumerate() {
        // The same material word holds the IOR on a glass actor.
        if !a.is_visible()
            || hidden.get(i) == Some(&true)
            || a.mat.glow <= 0.
            || a.flags & crate::scene::GLASS != 0
        {
            continue;
        }
        let (p, q) = transforms
            .get(i)
            .copied()
            .unwrap_or_else(|| (a.pos, Quat::euler(a.rot)));
        let pulse = if transforms.is_empty() && a.action == PULSE {
            1. + (a.speed * time + a.phase).sin() * a.amplitude.clamp(0., 1.)
        } else {
            1.
        };
        let (pos, color, energy, range) = match a.kind {
            POINT => (p, a.mat.color, a.mat.glow, a.range),
            LAMP => (
                p + q.rotate(Y * 0.84 * a.size.y),
                a.mat.color,
                a.mat.glow * 2.,
                a.range,
            ),
            CHARGE => (p, a.mat.color, a.mat.glow * 0.89, a.range * 1.6),
            PYLON => (
                p + q.rotate(Y * 0.713 * a.size.y),
                v(1., 0.46, 0.12),
                a.mat.glow * 2.7,
                a.range,
            ),
            GATE => (
                p - q.rotate(Y * 0.27 * a.size.y),
                v(1., 0.365, 0.094),
                a.mat.glow * 13.,
                a.size.x * 0.52,
            ),
            _ => (p, a.mat.color, a.mat.glow * 2., a.range),
        };
        let reach = range * range;
        let distance2 = (pos - eye).len2();
        let mut weight = energy * reach / (0.1 + reach + distance2);
        // Keep authored local accents in a neon-heavy scene. The extra score
        // fades to zero by 32 m and never affects the actual light energy.
        if a.flags & crate::scene::PRIORITY_LIGHT != 0 && weight >= 0.0002 {
            weight += 48. * (1. - distance2 / 1024.).max(0.).powi(2);
        }
        let skip = weight < 0.0002 || (count == MAX_LIGHTS && weight <= weights[0]);
        #[cfg(feature = "tiled_lights")]
        let collect = grid.as_ref().is_some_and(|g| g.enabled);
        #[cfg(not(feature = "tiled_lights"))]
        let collect = false;
        if skip && !collect {
            continue;
        }
        // A baked fixture still contributes live specular, atmosphere and GI.
        // Set the spare component before either light list takes its copy.
        let unbaked = cfg!(feature = "surfaces")
            && a.kind == POINT
            && a.flags & crate::scene::UNBAKED_LIGHT != 0;
        #[cfg_attr(not(feature = "rect_lights"), allow(unused_mut))]
        let mut light = Light {
            pos_radius: pos.with(range),
            #[cfg(feature = "spotlights")]
            cone: if a.flags & crate::scene::SPOT_LIGHT != 0 && a.kind == POINT {
                q.rotate(-Z)
                    .with(a.size.x.clamp(1., 89.).to_radians().cos())
            } else {
                [0.; 4]
            },
            power: ((color * color) * (energy * pulse)).with(f32::from(unbaked)),
            #[cfg(feature = "rect_lights")]
            rect_u: [0.; 4],
            #[cfg(feature = "rect_lights")]
            rect_v: [0.; 4],
        };
        #[cfg(feature = "rect_lights")]
        if a.kind == POINT && a.flags & crate::scene::RECT_LIGHT != 0 {
            rect::set_panel(&mut light, a, q);
        }
        #[cfg(feature = "local_shadows")]
        if a.kind == POINT && a.flags & crate::scene::RECT_LIGHT == 0 {
            rect::set_punctual(&mut light, a, q);
        }
        // A tile decides its own coverage. The legacy ranking remains
        // available to secondary effects and constrained devices.
        #[cfg(feature = "tiled_lights")]
        let source = if let Some(g) = grid.as_deref_mut().filter(|g| g.enabled) {
            g.push(a.id, _scope, q.rotate(-Z), light)
        } else {
            usize::MAX
        };
        if skip {
            continue;
        }
        let mut slot;
        if count < MAX_LIGHTS {
            slot = count;
            count += 1;
            while slot > 0 {
                let parent = (slot - 1) / 2;
                if weights[parent] <= weight {
                    break;
                }
                weights[slot] = weights[parent];
                frame.lights[slot] = frame.lights[parent];
                #[cfg(feature = "tiled_lights")]
                if let Some(g) = grid.as_deref_mut() {
                    g.ranked[slot] = g.ranked[parent];
                }
                slot = parent;
            }
        } else {
            slot = 0;
            while slot * 2 + 1 < count {
                let left = slot * 2 + 1;
                let next = if left + 1 < count && weights[left + 1] < weights[left] {
                    left + 1
                } else {
                    left
                };
                if weight <= weights[next] {
                    break;
                }
                weights[slot] = weights[next];
                frame.lights[slot] = frame.lights[next];
                #[cfg(feature = "tiled_lights")]
                if let Some(g) = grid.as_deref_mut() {
                    g.ranked[slot] = g.ranked[next];
                }
                slot = next;
            }
        }
        weights[slot] = weight;
        frame.lights[slot] = light;
        #[cfg(feature = "tiled_lights")]
        if let Some(g) = grid.as_deref_mut() {
            g.ranked[slot] = source;
        }
    }
    frame.options[2] = count as f32;
}
impl Renderer {
    pub fn new(scene: &mut Scene) -> Self {
        setup_programs();
        let mut visibility = Visibility::new();
        visibility.update_ground(scene);
        visibility.scatter(scene);
        #[cfg(feature = "radiance")]
        let radiance = {
            let mut field = crate::radiance::Field::new(scene);
            field.set_environment(&visibility.environment);
            field
        };
        Self {
            #[cfg(feature = "surfaces")]
            illumination: None,
            #[cfg(feature = "radiance")]
            radiance,
            #[cfg(all(feature = "shadow_pages", not(feature = "stable_sun")))]
            pages: Default::default(),
            #[cfg(feature = "stable_sun")]
            pages: {
                let mut pages = crate::shadow_pages::ShadowPages::default();
                pages.set_stable_sun(true);
                pages
            },
            #[cfg(feature = "shadow_pages")]
            pages_enabled: true,
            #[cfg(feature = "upscale")]
            scale: 75,
            #[cfg(feature = "upscale")]
            display: [0, 0],
            #[cfg(feature = "upscale")]
            motion: Default::default(),
            #[cfg(all(
                any(feature = "taa", feature = "exposure", feature = "surface_cache"),
                not(feature = "upscale")
            ))]
            view: Default::default(),
            #[cfg(feature = "taa")]
            sequence: Default::default(),
            #[cfg(feature = "horizon_ao")]
            horizon: None,
            visibility,
            #[cfg(feature = "weather")]
            weather: crate::weather::Weather::from_settings(&scene.settings),
            #[cfg(feature = "probes")]
            probe: Default::default(),
            #[cfg(feature = "reflection_maps")]
            captures: captures::Uniforms::empty(),
            #[cfg(feature = "surface_cache")]
            cache: cache::State::empty(),
            #[cfg(feature = "exposure")]
            exposure: Default::default(),
            #[cfg(feature = "exposure")]
            metering: Default::default(),
            #[cfg(feature = "stellar")]
            stellar: [[0.; 4]; 3],
            #[cfg(feature = "satellite")]
            satellite: [0.; 4],
            #[cfg(feature = "swell")]
            swell: None,
            #[cfg(feature = "buoyancy")]
            wake: [[0; 4]; 2],
            #[cfg(feature = "canopy")]
            canopy: [0.; 4],
            #[cfg(feature = "aerial")]
            aerial: [[0.; 4]; 2],
            #[cfg(feature = "tiled_lights")]
            grid: Default::default(),
            #[cfg(feature = "rect_lights")]
            rect: Default::default(),
            #[cfg(feature = "contact_shadows")]
            contacts_enabled: true,
            #[cfg(feature = "contact_shadows")]
            contact: contact::State::default(),
            #[cfg(feature = "texture_stream")]
            tiles: Default::default(),
            aurora: scene.preset == Some(4),
            #[cfg(feature = "wildlife")]
            flock: (scene.preset == Some(0)).then(crate::animation::Flock::new),
            prev: M4::IDENTITY,
            size: [0; 3],
            stats: Stats::default(),
            reset: true,
            invalidate_sun: true,
            index: 0,
            last_shadow: [M4::IDENTITY; 2],
            last_update: [0; 2],
            mirror_pose: [0.; 6],
            mirror_frame: 0,
            mirror_valid: false,
            #[cfg(feature = "storm_sky")]
            mirror_lightning: 0,
            splashes: Default::default(),
            splash_count: 0,
        }
    }
    #[cfg(feature = "gameplay")]
    pub fn impacts(&mut self, game: Option<&crate::runtime::Game>) {
        self.splash_count = 0;
        if !cfg!(any(feature = "water", feature = "particles")) {
            return;
        }
        if let Some(game) = game {
            for &[x, z, t, strength] in &game.splashes {
                let age = game.state.time - t;
                if strength > 0. && (0.0..3.2).contains(&age) {
                    self.splashes[self.splash_count] = [x, z, age, strength];
                    self.splash_count += 1;
                }
            }
        }
    }
    /// Restart the jitter sequence and all amortized refresh intervals.
    pub fn rewind(&mut self) {
        #[cfg(feature = "weather")]
        self.weather.rewind();
        #[cfg(feature = "radiance")]
        self.radiance.rewind();
        #[cfg(feature = "shadow_pages")]
        self.pages.invalidate();
        self.index = 0;
        self.mirror_valid = false;
        self.last_update = [0; 2];
        self.invalidate();
    }
    pub fn invalidate(&mut self) {
        self.invalidate_sun = true;
        #[cfg(feature = "probes")]
        self.probe.invalidate();
        self.reset = true;
    }
    pub fn update_scene(&mut self, scene: &mut Scene, scatter: bool) {
        #[cfg(feature = "weather")]
        self.weather.sync_scene(&scene.settings);
        self.aurora = scene.preset == Some(4);
        #[cfg(feature = "wildlife")]
        if scene.preset == Some(0) {
            self.flock.get_or_insert_with(crate::animation::Flock::new);
        } else {
            self.flock = None;
        }
        self.visibility.update_ground(scene);
        #[cfg(feature = "radiance")]
        self.radiance.set_scene(scene);
        if scatter {
            self.visibility.scatter(scene);
        }
        #[cfg(feature = "radiance")]
        self.radiance.set_environment(&self.visibility.environment);
        self.invalidate();
    }
    /// Percent of the output dimensions to shade. History remains at display resolution.
    #[cfg(feature = "upscale")]
    pub fn set_scale(&mut self, percent: u32) {
        let ceiling = if cfg!(feature = "supersample") {
            200
        } else {
            100
        };
        let s = percent.clamp(50, ceiling);
        if self.scale != s {
            self.scale = s;
            self.reset = true;
        }
    }
    #[cfg(feature = "upscale")]
    pub fn scale(&self) -> u32 {
        self.scale
    }
    #[cfg(all(feature = "stream_budget", feature = "shadow_pages"))]
    pub(crate) fn page_limits(&mut self, grant: Option<(u32, u32)>) {
        if self.pages.stream.map(|p| p.0) != grant.map(|p| p.0) {
            self.size = [0; 3];
            self.pages.invalidate();
        }
        self.pages.stream = grant;
    }

    fn targets(&mut self, w: u32, h: u32, quality: u32, shadow: u32) {
        if self.size == [w, h, quality] {
            return;
        }
        // A host can fail in the middle of allocating a target set. Never mark
        // either the old or the requested configuration as complete in that case.
        self.size = [0; 3];
        self.invalidate();
        if cfg!(feature = "shadows") {
            gpu::target(4, shadow, shadow, gpu::SHADOW);
            gpu::target(5, shadow, shadow, gpu::SHADOW);
            gpu::target(20, shadow / 2, shadow / 2, gpu::SHADOW);
        }
        #[cfg(feature = "shadow_pages")]
        {
            #[cfg(feature = "stream_budget")]
            let quality = self
                .pages
                .stream
                .map_or(quality, |(cap, _)| quality.min(cap));
            let atlas = crate::shadow_pages::atlas_size(quality);
            gpu::target(27, atlas, atlas, gpu::SHADOW);
        }
        gpu::target(6, w, h, gpu::G_BUFFER);
        gpu::target(11, w, h, gpu::COLOR);
        gpu::target(19, w, h, gpu::COLOR);
        #[cfg(feature = "exposure")]
        {
            gpu::target(46, 32, 18, gpu::COLOR);
            gpu::target(47, 1, 1, gpu::COLOR);
            gpu::target(48, 1, 1, gpu::COLOR);
        }
        if cfg!(feature = "taa") {
            #[cfg(feature = "upscale")]
            let [w, h] = self.display;
            gpu::target(17, w, h, gpu::COLOR);
            gpu::target(18, w, h, gpu::COLOR);
        }
        if cfg!(feature = "indirect") {
            gpu::target(10, w / 2, h / 2, gpu::COLOR);
        }
        if cfg!(feature = "volumetrics") {
            gpu::target(13, w / 4, h / 4, gpu::COLOR);
        }
        if cfg!(feature = "bloom") {
            // Bloom reads the resolved image. Supersampling the scene
            // must not tighten the lens halo or grow these targets.
            #[cfg(feature = "supersample")]
            let (w, h) = (w.min(self.display[0]), h.min(self.display[1]));
            for id in [14, 15, 16] {
                gpu::target(id, w / 4, h / 4, gpu::COLOR);
            }
        }
        if cfg!(feature = "water") {
            let div = [4, 3, 2, 2][quality as usize];
            gpu::target(21, w / div, h / div, gpu::COLOR);
            gpu::target(22, w / div, h / div, gpu::G_BUFFER);
        }
        self.size = [w, h, quality];
    }
    fn draw(&mut self, program: u32, target: u32, flags: u32, param: f32, list: &List) {
        gpu::pass(program, target, flags | gpu::GEOMETRY, [param, 0., 0., 0.]);
        gpu::draws(&list.calls);
        self.stats.triangles += list.triangles;
        self.stats.draws += list.calls.len() as u32;
        self.stats.passes += 1;
    }
    fn main_geometry(&mut self, list: &List) {
        // Solid geometry writes depth before the terrain and cutout plants.
        // Specializing the material paths avoids running the large triplanar
        // shader for thousands of tiny leaves and allows early depth rejection.
        let mut flags = gpu::GEOMETRY;
        for (program, draws) in [
            (SOLID_PASS, &list.calls[list.terrain_end..list.plant_start]),
            (TERRAIN_PASS, &list.calls[..list.terrain_end]),
            (PLANT_PASS, &list.calls[list.plant_start..]),
        ] {
            if !draws.is_empty() {
                gpu::pass(program, 6, flags, [0.; 4]);
                gpu::draws(draws);
                flags |= gpu::PRESERVE;
            }
        }
        if flags == gpu::GEOMETRY {
            gpu::pass(SOLID_PASS, 6, flags, [0.; 4]);
        }
        self.stats.triangles += list.triangles;
        self.stats.draws += list.calls.len() as u32;
        self.stats.passes += 1;
    }
    fn screen(&mut self, program: u32, target: u32, x: f32, y: f32) {
        let flags = if program == LIGHTING && x > 0.5 {
            gpu::MIRROR
        } else {
            0
        };
        gpu::pass(program, target, flags, [x, y, 0., 0.]);
        self.stats.draws += 1;
        self.stats.passes += 1;
    }
    pub fn render(&mut self, frame: RenderInput<'_>, prepare: impl FnOnce(&mut Visibility)) {
        self.render_world(
            #[cfg(feature = "partition")]
            None,
            frame,
            prepare,
        );
    }
    pub(crate) fn render_world(
        &mut self,
        #[cfg(feature = "partition")] stream: Option<&crate::partition::Stream>,
        frame: RenderInput<'_>,
        prepare: impl FnOnce(&mut Visibility),
    ) {
        let RenderInput {
            settings: s,
            actors,
            camera,
            time,
            transforms,
            hidden,
            options: o,
        } = frame;
        let q = o.quality.min(3);
        let width = (o.width.clamp(16, 8192) + 1) & !1;
        let height = (o.height.clamp(16, 8192) + 1) & !1;
        let shadow = [1024, 1536, 2048, 3072][q as usize];
        #[cfg(feature = "upscale")]
        let (width, height) = {
            if self.display != [width, height] {
                self.display = [width, height];
                self.size = [0; 3];
            }
            // Restrict both axes together at the maximum target dimension.
            #[cfg(feature = "supersample")]
            let scale = self.scale.min(8192 * 100 / width.max(height));
            #[cfg(not(feature = "supersample"))]
            let scale = self.scale;
            let scaled = |n: u32| ((n * scale + 100) / 200 * 2).max(16);
            (scaled(width), scaled(height))
        };
        self.targets(width, height, q, shadow);
        let (w, h) = (width as f32, height as f32);
        let sun = sunlight(s);
        let eye = camera.pos;
        #[cfg(feature = "upscale")]
        if self.motion.camera(*camera, o.taa) {
            self.reset = true;
        }
        #[cfg(all(
            any(feature = "taa", feature = "exposure", feature = "surface_cache"),
            not(feature = "upscale")
        ))]
        if self.view.camera(*camera, cfg!(feature = "taa") && o.taa) {
            self.reset = true;
        }
        #[cfg(feature = "taa")]
        let (jitter, history) = self.sequence.next(w, h, self.reset, o.taa);
        // Once spatial samples straddle the output pixel, camera jitter
        // can flip the depth used by the lens between unrelated surfaces.
        // At 150% and above keep the grid still, but continue reprojecting
        // temporal history for motion, reflection and indirect-light noise.
        #[cfg(feature = "supersample")]
        let jitter = {
            let gain = (3. - 2. * w / self.display[0] as f32).clamp(0., 1.);
            jitter.map(|v| v * gain)
        };
        #[cfg(not(feature = "taa"))]
        let (jitter, history) = ([0.; 2], 0.);
        #[cfg(feature = "upscale")]
        let aspect = self.display[0] as f32 / self.display[1] as f32;
        #[cfg(not(feature = "upscale"))]
        let aspect = w / h;
        let (clip, world) = camera.matrices(aspect, jitter);
        let ahead = -camera.axes()[2];
        let near = if cfg!(feature = "shadows") {
            sun_camera(eye + ahead * 14., sun, 38., 160., shadow as f32)
        } else {
            M4::IDENTITY
        };
        let far = if cfg!(feature = "shadows") {
            sun_camera(eye + ahead * 52., sun, 154., 360., shadow as f32)
        } else {
            M4::IDENTITY
        };
        #[cfg(feature = "weather")]
        let weather = self.weather.sample(s, time, eye, q, self.reset);
        #[cfg(feature = "weather")]
        let water = weather.water;
        #[cfg(not(feature = "weather"))]
        let water = if cfg!(feature = "water") {
            s[WATER_ON]
        } else {
            0.
        };
        let reflect = water > 0.5 && q > 0 && eye.y > s[WATER] && ahead.y < 0.82;
        let lake = [s[WATER], s[WAVES], water, reflect as u32 as f32];
        #[cfg(feature = "swell")]
        let (lake, swell) = crate::swell::uniforms(self.swell, time, eye, lake);
        let mut frame = Frame {
            clip,
            world,
            previous: self.prev,
            shadow0: near,
            shadow1: far,
            eye: eye.with(time),
            sun: sun.with(s[SUN_POWER] * smooth(-0.02, 0.095, sun.y)),
            sunlight: ONE
                .lerp(v(1., 0.714, 0.441), s[SUN_WARMTH])
                .with(s[AMBIENT]),
            sky: [s[SKY], s[CLOUDS], s[WIND], 1.],
            air: [s[FOG], s[FOG_HEIGHT], s[HAZE], s[MIST]],
            #[cfg(feature = "weather")]
            weather: weather.uniforms,
            lake,
            #[cfg(feature = "swell")]
            swell,
            #[cfg(feature = "buoyancy")]
            wake: self.wake,
            water_color: [s[WATER_RED], s[WATER_GREEN], s[WATER_BLUE], s[MOTES]],
            grade: [s[EXPOSURE], s[CONTRAST], s[SATURATION], s[VIGNETTE]],
            lens: [s[BLOOM], s[SHARPEN], history, 0.],
            effects: [s[AO], s[BOUNCE], s[SHAFTS], s[SNOW]],
            size: [w, h, 1. / w, 1. / h],
            #[cfg(all(feature = "taa", not(feature = "upscale")))]
            resolve: [1. / w, 1. / h, jitter[0] * 0.5, jitter[1] * 0.5],
            #[cfg(feature = "upscale")]
            resolve: [
                1. / self.display[0] as f32,
                1. / self.display[1] as f32,
                jitter[0] * 0.5,
                jitter[1] * 0.5,
            ],
            options: [q as f32, s[TERRAIN], 0., (self.index % 1024) as f32],
            debug: [
                o.debug as f32,
                o.selected as f32,
                o.grid as u32 as f32,
                shadow as f32,
            ],
            focus: [
                s[FOCUS],
                s[APERTURE],
                self.splash_count as f32,
                self.aurora as u32 as f32,
            ],
            cursor: o.cursor,
            splashes: self.splashes,
            #[cfg(feature = "reflection_maps")]
            captures: self.captures,
            #[cfg(feature = "exposure")]
            exposure: self
                .metering
                .step(self.exposure, time, self.reset, o.debug != 0),
            #[cfg(feature = "canopy")]
            canopy: self.canopy,
            #[cfg(feature = "stellar")]
            stellar: self.stellar,
            #[cfg(feature = "satellite")]
            satellite: self.satellite,
            #[cfg(feature = "aerial")]
            aerial: self.aerial,
            ..Frame::default()
        };
        #[cfg(feature = "surfaces")]
        if let Some([sky, solar]) = self.illumination {
            frame.sky_tint = sky.with(1.);
            frame.sunlight = (V3::from(&frame.sunlight) * solar).with(s[AMBIENT]);
        }
        #[cfg(feature = "horizon_ao")]
        horizon::prepare(self.horizon, &mut frame);
        #[cfg(all(feature = "partition", feature = "tiled_lights"))]
        let emitters = stream
            .into_iter()
            .flat_map(crate::partition::Stream::scoped_emitters);
        #[cfg(all(feature = "partition", not(feature = "tiled_lights")))]
        let emitters = stream
            .into_iter()
            .flat_map(crate::partition::Stream::emitters)
            .map(|a| (0, a));
        #[cfg(not(feature = "partition"))]
        let emitters = std::iter::empty();
        collect_lights(
            &mut frame,
            actors,
            transforms,
            hidden,
            time,
            emitters,
            #[cfg(feature = "tiled_lights")]
            Some(&mut self.grid),
        );
        #[cfg(feature = "rect_lights")]
        self.rect.configure(&mut frame);
        #[cfg(all(feature = "rect_lights", feature = "tiled_lights"))]
        self.grid
            .configure_panels(self.rect.enabled, self.rect.shadows);
        lights::bin(&mut frame);
        #[cfg(feature = "weather")]
        crate::weather::bin_mist(&mut frame);
        #[cfg(feature = "radiance")]
        {
            self.radiance.update(actors, transforms, hidden, &mut frame);
            if let Some((w, h, bytes)) = self.radiance.upload() {
                gpu::upload_rgba8(26, w, h, bytes);
            }
        }
        self.visibility.begin(actors, transforms, hidden);
        #[cfg(feature = "wildlife")]
        if let Some(flock) = self.flock.as_mut() {
            for (slot, mesh, transforms) in flock.sample(time, eye) {
                self.visibility.skinned(
                    356 + slot,
                    mesh,
                    transforms,
                    crate::scene::Surface::default(),
                    60004,
                );
            }
        }
        prepare(&mut self.visibility);
        #[cfg(feature = "contact_shadows")]
        if self.contacts_enabled {
            self.visibility.contacts(&mut frame, eye, &mut self.contact);
        } else {
            self.contact.stats = contact::ContactStats::default();
        }
        #[cfg(feature = "stable_sun")]
        let mut flush_pages = self.invalidate_sun;
        #[cfg(feature = "shadows")]
        if self.visibility.casters_changed() {
            self.invalidate_sun = true;
            #[cfg(feature = "stable_sun")]
            {
                flush_pages = flush_pages || self.visibility.update_sun_pages(&mut self.pages);
            }
        }
        #[cfg(feature = "virtual_geometry")]
        {
            self.visibility.virtual_geometry.height = height;
        }
        // A stationary camera has a stationary culling frustum. Widen it by
        // one pixel to include all sample offsets in the jitter sequence.
        let mut visible_clip = clip;
        if cfg!(feature = "taa") && o.taa {
            for i in [0, 4, 8, 12] {
                let z = clip.0[i + 3];
                visible_clip.0[i] = (clip.0[i] + jitter[0] * z) / (1. + 2. / w);
                visible_clip.0[i + 1] = (clip.0[i + 1] + jitter[1] * z) / (1. + 2. / h);
            }
        }
        #[cfg(feature = "occlusion")]
        self.visibility.prepare_occlusion(
            camera.matrices(aspect, [0., 0.]).0,
            visible_clip,
            width,
            height,
        );
        let primary = self.visibility.collect(visible_clip, View::Primary, eye, q);
        #[cfg(all(
            any(feature = "geometry_views", feature = "instancing"),
            feature = "virtual_geometry"
        ))]
        if self.visibility.virtual_geometry.secondary_changed() {
            #[cfg(all(feature = "geometry_views", feature = "probes"))]
            self.probe.invalidate();
            self.invalidate_sun = true;
            #[cfg(feature = "stable_sun")]
            {
                flush_pages = true;
            }
            self.mirror_valid = false;
        }
        #[cfg(feature = "transmission")]
        let glass = self.visibility.glass(visible_clip, eye, q);
        #[cfg(feature = "transmission")]
        if !glass.is_empty() {
            gpu::target(45, width, height, gpu::COLOR);
        }
        #[cfg(feature = "texture_stream")]
        self.tiles
            .prepare(&mut frame, &self.visibility, &primary, visible_clip);
        #[cfg(feature = "upscale")]
        self.motion
            .prepare(&mut self.visibility.instances, &mut frame);
        #[cfg(feature = "shadow_pages")]
        let mut page_jobs = Vec::new();
        #[cfg(feature = "shadow_pages")]
        if self.pages_enabled {
            #[cfg(not(feature = "stable_sun"))]
            let flush_pages = self.invalidate_sun;
            for job in self.pages.plan(camera, &mut frame, flush_pages) {
                let list = self.visibility.collect(job.clip, View::SunNear, eye, q);
                self.pages.track_wind(&job, &list);
                page_jobs.push((job, list));
            }
        } else {
            self.pages.invalidate();
        }
        let mut shadows = [None, None];
        if cfg!(feature = "shadows") {
            for (i, (mat, view)) in [(near, View::SunNear), (far, View::SunFar)]
                .into_iter()
                .enumerate()
            {
                let period = if i == 0 && s[WIND] > 0. {
                    [18, 13, 9, 5][q as usize]
                } else {
                    u32::MAX
                };
                if self.invalidate_sun
                    || self.last_shadow[i] != mat
                    || self.index.wrapping_sub(self.last_update[i]) >= period
                {
                    shadows[i] = Some(self.visibility.collect(mat, view, eye, q));
                    self.last_shadow[i] = mat;
                    self.last_update[i] = self.index;
                }
            }
        }
        // Moving platforms, pickups and projectiles update independently of
        // the cached terrain/foliage cascades. No depth copy is necessary.
        let moving = if cfg!(feature = "shadows") {
            self.visibility.collect(near, View::MovingShadow, eye, q)
        } else {
            List::empty()
        };
        frame.lens[3] = (!moving.calls.is_empty()) as u32 as f32;
        let pose = camera.encode();
        // Lower qualities reuse the reflected view for several still frames.
        // Match a scripted flash on both sides of the horizon, including expiry.
        #[cfg(feature = "storm_sky")]
        {
            let lightning = frame.weather.weather_flow[3] as u32;
            if self.mirror_lightning != lightning {
                self.mirror_valid = false;
                self.mirror_lightning = lightning;
            }
        }
        let refresh = !self.mirror_valid
            || self.reset
            || self.mirror_pose != pose
            || self.index.wrapping_sub(self.mirror_frame) >= [1, 5, 3, 1][q as usize];
        self.mirror_valid = reflect;
        let mirror = if reflect && refresh {
            self.mirror_pose = pose;
            self.mirror_frame = self.index;
            let flip = M4::basis(X, -Y, Z, Y * (2. * s[WATER]));
            Some(
                self.visibility
                    .collect(clip * flip, View::Reflection, eye, q),
            )
        } else {
            None
        };
        #[cfg(feature = "probes")]
        let captures = self.probe.prepare(&mut self.visibility, &mut frame, eye, q);
        #[cfg(all(feature = "local_shadows", feature = "tiled_lights"))]
        {
            // Different streamed cells may assign the same local actor ID.
            self.rect.scopes = self
                .grid
                .ranked
                .map(|i| self.grid.sources.get(i).map_or(0, |source| source.scope));
        }
        #[cfg(feature = "rect_lights")]
        let panels = self.rect.prepare(
            &mut self.visibility,
            &mut frame,
            self.index,
            self.invalidate_sun,
        );
        self.stats = Stats {
            visible: primary.visible,
            objects: self.visibility.total,
            main_triangles: primary.triangles,
            width,
            height,
            ..Stats::default()
        };
        #[cfg(feature = "card_occluders")]
        self.cache
            .occluders
            .sample(actors, transforms, hidden, time);
        #[cfg(feature = "surface_cache")]
        let cards = self.cache.plan(&mut frame, self.reset);
        #[cfg(feature = "surface_cache")]
        let inspect = cards.inspect;
        #[cfg(not(feature = "surface_cache"))]
        let inspect = false;
        if inspect {
            frame.debug[0] = 9.;
        }
        #[cfg(feature = "tiled_lights")]
        {
            self.grid.sync_ranked(&frame);
            self.grid.upload(&frame);
        }
        gpu::submit(&frame, &self.visibility.instances);
        #[cfg(feature = "surface_cache")]
        if cards.relight {
            self.screen(cache::RELIGHT, cache::LIT, 0., 0.);
        }
        #[cfg(feature = "radiosity")]
        {
            let job = &cards.transfer;
            #[cfg(feature = "transport_links")]
            {
                let draws = job.links.submit();
                self.stats.draws += draws;
                self.stats.passes += draws;
            }
            if job.rows != 0 {
                gpu::pass(
                    cache::radiosity::PASS,
                    job.write,
                    gpu::PRESERVE,
                    [job.read as f32, job.start as f32, job.rows as f32, 0.],
                );
                self.stats.draws += 1;
                self.stats.passes += 1;
            }
        }
        #[cfg(feature = "rect_lights")]
        for (param, list) in panels {
            gpu::pass(SHADOW, rect::ATLAS, gpu::GEOMETRY | gpu::DEPTH_ONLY, param);
            gpu::draws(&list.calls);
            self.stats.triangles += list.triangles;
            self.stats.draws += list.calls.len() as u32;
            self.stats.passes += 1;
        }
        #[cfg(feature = "probes")]
        for (face, list) in captures {
            self.draw(probes::PROGRAM, 31, 0, face as f32, &list);
        }
        for (i, list) in shadows.iter().enumerate() {
            if let Some(draws) = list {
                self.draw(SHADOW, 4 + i as u32, gpu::DEPTH_ONLY, i as f32, draws);
            }
        }
        if !moving.calls.is_empty() {
            self.draw(SHADOW, 20, gpu::DEPTH_ONLY, 0., &moving);
        }
        #[cfg(feature = "shadow_pages")]
        for (job, list) in page_jobs {
            gpu::pass(SHADOW, 27, gpu::GEOMETRY | gpu::DEPTH_ONLY, job.param);
            gpu::draws(&list.calls);
            self.stats.triangles += list.triangles;
            self.stats.draws += list.calls.len() as u32;
            self.stats.passes += 1;
        }
        if let Some(mirror) = mirror {
            self.draw(GEOMETRY, 22, gpu::MIRROR, 1., &mirror);
            self.screen(LIGHTING, 21, 1., 0.);
        }
        self.main_geometry(&primary);
        #[cfg(feature = "horizon_ao")]
        if frame.horizon[0] > 0. {
            self.screen(horizon::PASS, horizon::IMAGE, 0., 0.);
        }
        self.screen(LIGHTING, 11, 0., 0.);
        #[cfg(feature = "radiosity")]
        let bounce_atlas = cards.transfer.read as f32;
        #[cfg(all(feature = "surface_cache", not(feature = "radiosity")))]
        let bounce_atlas = 0.;
        #[cfg(feature = "surface_cache")]
        if cards.gather {
            self.screen(cache::TRACE, cache::RAW, bounce_atlas, 0.);
            self.screen(cache::FILTER, cards.write, cards.read as f32, 0.);
        }
        #[cfg(all(feature = "surface_cache", feature = "reflections"))]
        if cards.reflect {
            self.screen(cache::REFLECT, cache::GLOSS, bounce_atlas, 0.);
        }
        if cfg!(feature = "indirect") && (frame.effects[0] > 0. || frame.effects[1] > 0.) {
            #[cfg(feature = "surface_cache")]
            let probes = cards.write as f32;
            #[cfg(not(feature = "surface_cache"))]
            let probes = 0.;
            self.screen(INDIRECT, 10, probes, 0.);
        }
        let scatter = s[SHAFTS] > 0. || s[MIST] > 0.;
        #[cfg(feature = "aerial")]
        let scatter = scatter || self.aerial[0][0] > 0.;
        if cfg!(feature = "volumetrics") && scatter {
            self.screen(SCATTER, 13, 0., 0.);
        }
        #[cfg(feature = "surface_cache")]
        if inspect {
            // The graph uses the diagnostic to select the sampled image.
            // Reuse a spare pass word, independent of optional Frame offsets.
            #[cfg(feature = "render_graph")]
            let view = self.cache.diagnostic();
            #[cfg(not(feature = "render_graph"))]
            let view = 0.;
            self.screen(cache::INSPECT, 19, cards.write as f32, view);
        }
        if !inspect {
            // In the local-radiance diagnostic the lighting pass is already
            // the final image (see screenLight in the WebGPU resolve).
            #[cfg(all(feature = "render_graph", feature = "radiance"))]
            let local = (o.debug == 4 && frame.radiance[3] > 0.) as u32 as f32;
            #[cfg(not(all(feature = "render_graph", feature = "radiance")))]
            let local = 0.;
            self.screen(COMPOSE, 19, 0., local);
        }
        #[cfg(feature = "transmission")]
        if o.debug == 0 && !inspect {
            for (layer, list) in glass.iter().enumerate() {
                let keep = if layer == 0 { 0 } else { gpu::PRESERVE };
                self.draw(TRANSMISSION, 19, gpu::GLASS_COPY | keep, 0., list);
                self.stats.visible += list.visible;
                self.stats.main_triangles += list.triangles;
            }
        }
        let motes = if s[MOTES] > 0. && q > 0 {
            [0, 180, 360, 600][q as usize]
        } else {
            0
        };
        #[cfg(feature = "weather")]
        let motes = weather.rain_particles.unwrap_or(motes);
        let particles = motes + 28 * self.splash_count;
        if cfg!(feature = "particles") && particles > 0 && o.debug == 0 && !inspect {
            gpu::pass(
                PARTICLES,
                19,
                gpu::BLEND,
                [(6 * particles) as f32, motes as f32, 0., 0.],
            );
            self.stats.passes += 1;
            self.stats.draws += 1;
            self.stats.triangles += (particles * 2) as u32;
        }
        let current = if cfg!(feature = "taa") {
            let current = 17 + self.index % 2;
            self.screen(TEMPORAL, current, (35 - current) as f32, 0.);
            current
        } else {
            19
        };
        if cfg!(feature = "bloom") && s[BLOOM] > 0. {
            self.screen(BLUR, 14, current as f32, 0.);
            self.screen(BLUR, 15, 14., 1.);
            self.screen(BLUR, 16, 15., 2.);
        }
        #[cfg(feature = "exposure")]
        let meter = if o.debug == 0 && !inspect && self.exposure.strength > 0. {
            // Ping-pong the GPU history. Neither meter pass samples its own target.
            let target = 47 + self.index % 2;
            self.screen(METER, 46, current as f32, 0.);
            self.screen(ADAPT, target, (95 - target) as f32, 0.);
            target as f32
        } else {
            0.
        };
        #[cfg(not(feature = "exposure"))]
        let meter = 0.;
        self.screen(PRESENT, 0, current as f32, meter);
        gpu::finish();
        // Queue secondary refinement after submission so it can never
        // overwrite an optional page referenced by this frame's draws.
        #[cfg(feature = "geometry_views")]
        {
            #[cfg(feature = "probes")]
            let probes = self.probe.stats().active;
            #[cfg(not(feature = "probes"))]
            let probes = false;
            self.visibility
                .virtual_geometry
                .finish_views(reflect, probes);
        }
        // Both temporal paths store history on the fixed display grid.
        self.prev = if cfg!(feature = "taa") && o.taa {
            camera.matrices(aspect, [0., 0.]).0
        } else {
            clip
        };
        self.reset = false;
        self.invalidate_sun = false;
        self.index = self.index.wrapping_add(1);
    }
}
pub fn need_scatter(before: &Settings, after: &Settings) -> bool {
    [WATER, WATER_ON, FOREST, SCREE, MEADOW]
        .iter()
        .any(|&i| before[i] != after[i])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unbaked_points_keep_their_energy_and_flag_after_sorting() {
        use crate::scene::{SPOT_LIGHT, UNBAKED_LIGHT};
        let mut f = Frame::default();
        let mut moving = Actor::new(POINT, X);
        moving.id = 1;
        moving.flags = SPOT_LIGHT | UNBAKED_LIGHT;
        moving.mat.glow = 12.;
        let mut fixed = moving;
        fixed.flags = SPOT_LIGHT;
        fixed.pos = -Z;
        fixed.mat.glow = 6.;
        let encoded = Actor::decode(&moving.encode()).unwrap();
        assert_eq!(encoded.flags, moving.flags);
        local_lights(&mut f, &[encoded, fixed], &[], &[], 0., std::iter::empty());
        assert_eq!(f.options[2], 2.);
        let [a, b] = [f.lights[0], f.lights[1]];
        assert_eq!(a.power[3], 0.);
        assert_eq!(b.power[3], f32::from(cfg!(feature = "surfaces")));
        assert_eq!(V3::from(&b.power), V3::from(&a.power) * 2.);
    }
    #[test]
    fn glass_ior_is_never_an_emitter() {
        let mut f = Frame::default();
        let mut actor = Actor::new(crate::scene::kind::BOX, X);
        actor.flags = crate::scene::GLASS;
        actor.mat.glow = 1.52;
        local_lights(&mut f, &[actor], &[], &[], 0., std::iter::empty());
        assert_eq!(f.options[2], 0.);
        actor.flags = 0;
        local_lights(&mut f, &[actor], &[], &[], 0., std::iter::empty());
        assert_eq!(f.options[2], 1.);
    }
    #[cfg(feature = "partition")]
    #[test]
    fn streamed_lights_share_one_cap_and_use_their_own_poses() {
        let mut frame = Frame::default();
        let mut points = vec![Actor::new(POINT, X * 40.); MAX_LIGHTS];
        for point in &mut points {
            point.mat.glow = 1.;
        }
        let mut lamp = Actor::new(crate::scene::kind::BOX, Y * 2.);
        lamp.mat.glow = 4.;
        let mut hidden = vec![false; MAX_LIGHTS + 1];
        // An oversized gameplay array must not alias a streamed pose.
        hidden[MAX_LIGHTS] = true;
        let poses = vec![(X * 40., Quat::IDENTITY); MAX_LIGHTS + 1];
        local_lights(
            &mut frame,
            &points,
            &poses,
            &hidden,
            0.,
            std::iter::once(&lamp),
        );
        assert_eq!(frame.options[2], MAX_LIGHTS as f32);
        assert_eq!(
            frame
                .lights
                .iter()
                .filter(|l| l.pos_radius[1] == 2.)
                .count(),
            1
        );
    }
    #[test]
    fn priority_is_local_and_never_changes_brightness() {
        let mut f = Frame::default();
        let mut objects = vec![Actor::new(POINT, Z); MAX_LIGHTS];
        for obj in &mut objects {
            obj.mat.glow = 18.;
        }
        let mut lamp = Actor::new(POINT, 10. * X);
        lamp.mat.glow = 0.8;
        lamp.flags |= crate::scene::PRIORITY_LIGHT;
        objects.push(lamp);
        local_lights(&mut f, &objects, &[], &[], 0., std::iter::empty());
        let selected = f.lights.iter().find(|l| l.pos_radius[0] == 10.).unwrap();
        let mut reference = Frame::default();
        lamp.flags = 0;
        local_lights(&mut reference, &[lamp], &[], &[], 0., std::iter::empty());
        assert_eq!(selected.power, reference.lights[0].power);
        objects[MAX_LIGHTS].pos = 40. * X;
        local_lights(&mut f, &objects, &[], &[], 0., std::iter::empty());
        assert!(f.lights.iter().all(|l| l.pos_radius[0] == 0.));
    }
    #[test]
    fn closest_emitters_win_even_in_reverse_order() {
        let mut f = Frame::default();
        let objects: Vec<_> = (1..=200)
            .rev()
            .map(|i| Actor::new(POINT, X * i as f32))
            .collect();
        local_lights(&mut f, &objects, &[], &[], 0., std::iter::empty());
        let mut xs: Vec<_> = f.lights.iter().map(|l| l.pos_radius[0] as i32).collect();
        xs.sort_unstable();
        assert_eq!(xs, (1..=MAX_LIGHTS as i32).collect::<Vec<_>>());
    }
}
