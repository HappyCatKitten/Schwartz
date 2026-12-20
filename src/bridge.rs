//! Single-threaded WebAssembly ABI. A reusable transfer buffer avoids
//! allocating JS wrapper objects for every actor on every frame.
use crate::engine::{benchmark_pose, Engine};
use crate::math::*;
#[cfg(feature = "gameplay")]
use crate::player::Input;
use crate::render::{need_scatter, Options};
use crate::scene::{field, Actor, Camera, Scene, ACTOR_SIZE, CAMERA_SIZE, MAX_ACTORS, WORLD_SIZE};
use crate::terrain::Ground;
#[cfg(feature = "terrain")]
use crate::terrain::Stroke;
use std::cell::RefCell;

type Context = Engine;
thread_local! {
    static CONTEXT:RefCell<Option<Context>>=const{RefCell::new(None)};
    static BUFFER:RefCell<Vec<f32>>=const{RefCell::new(Vec::new())};
    #[cfg(feature="flora")]
    static ATLAS:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
}
fn with<R>(f: impl FnOnce(&mut Context) -> R) -> R {
    CONTEXT.with(|c| f(c.borrow_mut().as_mut().expect("call init first")))
}
fn buffer<R>(f: impl FnOnce(&mut Vec<f32>) -> R) -> R {
    BUFFER.with(|b| f(&mut b.borrow_mut()))
}
#[no_mangle]
pub extern "C" fn transfer(floats: usize) -> *mut f32 {
    if floats > 24 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    buffer(|b| {
        if b.len() < floats {
            b.resize(floats, 0.);
        }
        b.as_mut_ptr()
    })
}
#[cfg(feature = "flora")]
#[no_mangle]
pub extern "C" fn foliage() -> *const u8 {
    ATLAS.with(|store| {
        let mut b = store.borrow_mut();
        *b = crate::flora::atlas();
        b.as_ptr()
    })
}
#[cfg(feature = "triangle_trace")]
mod rays;

fn prepare_engine() {
    // The host uploaded the atlas synchronously. Reuse that allocation for
    // terrain and scenery and avoid retaining a level-sized transfer area.
    #[cfg(feature = "flora")]
    ATLAS.with(|b| *b.borrow_mut() = Vec::new());
    reset_transfer();
}
fn reset_transfer() {
    buffer(|b| {
        if b.capacity() > MAX_ACTORS * ACTOR_SIZE {
            *b = Vec::new();
        }
    });
    transfer(256);
}
#[no_mangle]
pub extern "C" fn init(preset: u32) {
    prepare_engine();
    CONTEXT.with(|c| *c.borrow_mut() = Some(Engine::new(Scene::new(preset.min(4)))));
}
/// A packaged level can be the first call. Build its resources directly,
/// without constructing and discarding a temporary stage.
#[cfg(feature = "levels")]
fn install(level: crate::level::Level) {
    prepare_engine();
    CONTEXT.with(|c| {
        let mut current = c.borrow_mut();
        if let Some(ctx) = current.as_mut() {
            level.load_into(ctx);
        } else {
            *current = Some(level.into_engine());
        }
    });
}
#[cfg(feature = "worlds")]
#[no_mangle]
pub extern "C" fn preset(kind: u32) {
    with(|ctx| {
        ctx.load(Scene::new(kind.min(4)));
    })
}
#[cfg(feature = "levels")]
#[no_mangle]
pub extern "C" fn load_level(size: usize) -> u32 {
    if size > crate::level::MAX_BYTES {
        return 0;
    }
    let level = buffer(|b| {
        if size > b.len() * 4 {
            return None;
        }
        // The exposed transfer buffer is live and immutable while decoding.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), size) };
        crate::level::Level::decode(bytes).ok()
    });
    let Some(level) = level else {
        return 0;
    };
    install(level);
    1
}
#[cfg(feature = "models")]
#[no_mangle]
pub extern "C" fn load_model(size: usize, slot: u32, showcase: u32) -> u32 {
    if size > crate::model::MAX_INPUT_BYTES || slot >= 256 {
        return 0;
    }
    let mesh = buffer(|b| {
        if size > b.len() * 4 {
            return None;
        }
        // The transfer buffer lives through the synchronous parsing call.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), size) };
        crate::level::read_model(bytes).ok()
    });
    let Some(mesh) = mesh else {
        return 0;
    };
    let kind = crate::scene::kind::CUSTOM + slot;
    if showcase != 0 {
        let Ok(level) = crate::level::Level::showcase(mesh) else {
            return 0;
        };
        install(level);
        crate::scene::kind::CUSTOM
    } else {
        with(|ctx| {
            #[cfg(feature = "partition")]
            if ctx.partition_uses_mesh(slot) {
                return 0;
            }
            ctx.renderer.visibility.custom(kind, &mesh);
            #[cfg(feature = "radiance")]
            ctx.renderer.radiance.custom(kind, &mesh);
            ctx.renderer.invalidate();
            kind
        })
    }
}
#[no_mangle]
pub extern "C" fn read_scene() -> usize {
    with(|ctx| {
        buffer(|b| {
            let scene = &ctx.scene;
            b.clear();
            b.extend_from_slice(&scene.settings);
            b.extend_from_slice(&scene.camera.encode());
            for actor in &scene.actors {
                b.extend_from_slice(&actor.encode());
            }
            if b.len() < 256 {
                b.resize(256, 0.);
            }
            scene.actors.len()
        })
    })
}
#[no_mangle]
pub extern "C" fn make_actor(kind: u32) {
    buffer(|b| b[..ACTOR_SIZE].copy_from_slice(&Actor::new(kind, ZERO).encode()))
}
// A POINT is an emitter with no visible surface. Its colour and intensity
// animate like its position. Rejecting global history on each light change
// makes unrelated edges shimmer. Mesh material edits still invalidate it.
#[cfg(feature = "upscale")]
fn invalidates_history(a: &Actor, b: &Actor) -> bool {
    a.id != b.id
        || a.kind != b.kind
        || a.flags != b.flags
        || (a.kind != crate::scene::kind::POINT && a.mat != b.mat)
}

#[no_mangle]
pub extern "C" fn set_actors(count: usize) -> u32 {
    if count > MAX_ACTORS {
        return 0;
    }
    with(|ctx| {
        buffer(|b| {
            if ctx.playing() {
                return 0;
            }
            let mut ids = std::collections::BTreeSet::new();
            let mut actors = Vec::with_capacity(count);
            if b.len() < count * ACTOR_SIZE {
                return 0;
            }
            for s in b[..count * ACTOR_SIZE].as_chunks::<ACTOR_SIZE>().0 {
                let Some(actor) = Actor::decode(s) else {
                    return 0;
                };
                if !ctx.renderer.visibility.supports(actor.kind) || !ids.insert(actor.id) {
                    return 0;
                }
                actors.push(actor);
            }
            #[cfg(feature = "upscale")]
            let reset = ctx.scene.actors.len() != actors.len()
                || ctx
                    .scene
                    .actors
                    .iter()
                    .zip(&actors)
                    .any(|(a, b)| invalidates_history(a, b));
            #[cfg(not(feature = "upscale"))]
            let reset = true;
            ctx.scene.actors = actors;
            ctx.renderer.reset |= reset;
            1
        })
    })
}
#[no_mangle]
pub extern "C" fn set_actor(index: usize) -> u32 {
    with(|ctx| {
        buffer(|b| {
            if ctx.playing() {
                return 0;
            }
            let Some(actor) = Actor::decode(b) else {
                return 0;
            };
            if !ctx.renderer.visibility.supports(actor.kind)
                || ctx
                    .scene
                    .actors
                    .iter()
                    .enumerate()
                    .any(|(i, a)| i != index && a.id == actor.id)
            {
                return 0;
            }
            let Some(a) = ctx.scene.actors.get_mut(index) else {
                return 0;
            };
            #[cfg(feature = "upscale")]
            let reset = invalidates_history(a, &actor);
            #[cfg(not(feature = "upscale"))]
            let reset = true;
            *a = actor;
            ctx.renderer.reset |= reset;
            1
        })
    })
}
#[no_mangle]
pub extern "C" fn settings() -> u32 {
    with(|ctx| {
        buffer(|b| {
            if b.len() < WORLD_SIZE
                || b[..WORLD_SIZE]
                    .iter()
                    .any(|a| !a.is_finite() || a.abs() > 100000.)
            {
                return 0;
            }
            let old = ctx.scene.settings;
            if !cfg!(feature = "terrain") && b[field::TERRAIN] < crate::terrain::STAGE as f32 {
                return 0;
            }
            if !cfg!(feature = "water") && b[field::WATER_ON] > 0.5 {
                return 0;
            }
            let playing = ctx.playing();
            let s = &mut ctx.scene.settings;
            if playing
                && [
                    field::TERRAIN,
                    field::SEED,
                    field::WATER,
                    field::WATER_ON,
                    field::FOREST,
                    field::MEADOW,
                    field::SCREE,
                ]
                .iter()
                .any(|&i| b[i] != s[i])
            {
                return 0;
            }
            s.copy_from_slice(&b[..WORLD_SIZE]);
            #[cfg(feature = "weather")]
            ctx.renderer.weather.sync_scene(s);
            let kind = (s[field::TERRAIN] as u32).min(3);
            let seed = s[field::SEED] as u32;
            let rebuild = kind != ctx.scene.ground.kind || seed != ctx.scene.ground.seed;
            let scatter = rebuild || need_scatter(&old, s);
            if rebuild {
                ctx.scene.ground = Ground::new(kind, seed);
            }
            if scatter {
                ctx.renderer.update_scene(&mut ctx.scene, true);
            } else if old[field::WIND] != s[field::WIND] {
                ctx.renderer.invalidate();
            } else {
                // Lens focus and aperture operate after temporal accumulation.
                // Keep the frame history during a rack focus or dolly zoom.
                ctx.renderer.reset |= old
                    .iter()
                    .zip(s.iter())
                    .enumerate()
                    .any(|(i, (a, b))| a != b && !matches!(i, field::FOCUS | field::APERTURE));
            }
            1
        })
    })
}
#[cfg(feature = "terrain")]
#[no_mangle]
pub extern "C" fn paint(count: usize, replace: u32, finish: u32) -> u32 {
    if count > 16000 {
        return 0;
    }
    with(|ctx| {
        buffer(|b| {
            if ctx.playing() || b.len() < count * 6 || !b[..count * 6].iter().all(|n| n.is_finite())
            {
                return 0;
            }
            let ground = &mut ctx.scene.ground;
            if replace != 0 {
                *ground = Ground::new(ground.kind, ground.seed);
            }
            for brush in b[..count * 6].as_chunks::<6>().0 {
                ground.brush(Stroke::from(brush));
            }
            ctx.renderer.update_scene(&mut ctx.scene, finish != 0);
            1
        })
    })
}
#[no_mangle]
pub extern "C" fn elevation(x: f32, z: f32) -> f32 {
    with(|ctx| ctx.scene.ground.height(x, z))
}
#[cfg(feature = "terrain")]
#[no_mangle]
pub extern "C" fn terrain_ray(x: f32, y: f32, aspect: f32) -> u32 {
    with(|ctx| {
        buffer(|b| {
            let c = &ctx.scene.camera;
            if let Some(p) = ctx.scene.ground.raycast(c.pos, c.ray(x, y, aspect), 1200.) {
                b[..3].copy_from_slice(&p.array());
                1
            } else {
                0
            }
        })
    })
}
#[no_mangle]
pub extern "C" fn rewind_effects() {
    with(Engine::rewind_effects)
}
#[no_mangle]
pub extern "C" fn frame(dt: f32) -> *const f32 {
    with(|ctx| {
        buffer(|b| {
            let options = Options {
                width: b[0] as u32,
                height: b[1] as u32,
                quality: b[2] as u32,
                debug: b[3] as u32,
                selected: b[4] as u32,
                grid: b[5] != 0.,
                taa: b[6] != 0.,
                cursor: [b[7], b[8], b[9], b[10]],
            };
            ctx.scene.camera = Camera::decode(&b[11..11 + CAMERA_SIZE]);
            if options.debug != ctx.options.debug || b[17] != 0. {
                ctx.renderer.reset = true;
            }
            ctx.options = options;
            #[cfg(feature = "gameplay")]
            {
                ctx.input = Input::from(&b[18..29]);
            }
            if b[29] > 0. {
                ctx.scene.camera = benchmark_pose(ctx.scene.camera, b[30]);
            }
            ctx.tick(dt);
            #[cfg(feature = "gameplay")]
            if let Some(game) = &mut ctx.game {
                if b[31] >= 15. && b[31] <= 110. {
                    game.player.camera.fov = b[31];
                }
            }
            ctx.draw();
            ctx.telemetry(b);
            b.as_ptr()
        })
    })
}
#[cfg(feature = "gameplay")]
#[no_mangle]
pub extern "C" fn waypoint() -> u32 {
    with(|ctx| {
        buffer(|b| {
            let ratio = ctx.options.width as f32 / ctx.options.height.max(1) as f32;
            let Some(info) = ctx.game.as_ref().and_then(|g| g.waypoint(ratio)) else {
                return 0;
            };
            b[..4].copy_from_slice(&info);
            1
        })
    })
}
#[cfg(feature = "gameplay")]
#[no_mangle]
pub extern "C" fn reduced_motion(active: bool) {
    with(|ctx| {
        if ctx.reduced_motion != active {
            ctx.reduced_motion = active;
            ctx.renderer.reset = true;
        }
    })
}
#[cfg(feature = "gameplay")]
#[no_mangle]
pub extern "C" fn play(mode: u32) {
    with(|ctx| {
        buffer(|b| {
            match mode {
                1 => ctx.start(false),
                2 => ctx.start(true),
                3 => ctx.paused = true,
                4 => ctx.paused = false,
                _ => ctx.stop(),
            }
            ctx.telemetry(b);
        })
    })
}
#[cfg(feature = "audio")]
use crate::audio::{Mixer, SoundState};
#[cfg(feature = "audio")]
thread_local! {
    static MIXER:RefCell<Option<Mixer>>=const{RefCell::new(None)};
}
#[cfg(feature = "audio")]
pub(crate) fn with_mixer<T>(f: impl FnOnce(Option<&mut Mixer>) -> T) -> T {
    MIXER.with_borrow_mut(|m| f(m.as_mut()))
}
#[cfg(feature = "audio")]
#[no_mangle]
pub extern "C" fn mixer_init(rate: f32) {
    MIXER.with(|m| *m.borrow_mut() = Some(Mixer::new(rate)));
}
#[cfg(feature = "audio")]
#[no_mangle]
pub extern "C" fn mix_audio(samples: usize, events: u32) -> *const f32 {
    if samples > 16384 {
        return std::ptr::null();
    }
    let mut state = with(|ctx| SoundState::from_engine(ctx));
    state.events = events;
    transfer(samples * 2);
    buffer(|b| {
        MIXER.with(|m| {
            if let Some(mixer) = m.borrow_mut().as_mut() {
                mixer.render(state, &mut b[..samples * 2]);
            } else {
                b[..samples * 2].fill(0.);
            }
        });
        b.as_ptr()
    })
}

/// Read-only, comma-separated ASCII list. Available before init().
#[no_mangle]
pub extern "C" fn modules_ptr() -> *const u8 {
    crate::MODULES.as_ptr()
}
#[no_mangle]
pub extern "C" fn modules_len() -> usize {
    crate::MODULES.len()
}
#[cfg(feature = "upscale")]
#[no_mangle]
pub extern "C" fn set_render_scale(percent: u32) {
    with(|ctx| ctx.renderer.set_scale(percent));
}
#[cfg(any(
    feature = "canopy",
    feature = "aerial",
    feature = "stellar",
    feature = "swell"
))]
fn effect<const N: usize>(
    enabled: u32,
    set: fn(&mut Engine, Option<[f32; N]>) -> Result<(), &'static str>,
) -> u32 {
    let values = match enabled {
        0 => None,
        1 => {
            let Some(values) = buffer(|b| b.get(..N)?.try_into().ok()) else {
                return 0;
            };
            Some(values)
        }
        _ => return 0,
    };
    with(|ctx| set(ctx, values).is_ok() as u32)
}
#[cfg(feature = "swell")]
#[no_mangle]
pub extern "C" fn set_swell(enabled: u32) -> u32 {
    effect(enabled, Engine::set_swell)
}
#[cfg(feature = "buoyancy")]
#[no_mangle]
pub extern "C" fn set_wake(enabled: u32) -> u32 {
    effect(enabled, Engine::set_wake)
}
#[cfg(feature = "swell")]
#[no_mangle]
pub extern "C" fn sample_swell(x: f32, z: f32, seconds: f32) -> u32 {
    let Some(s) = with(|ctx| ctx.sample_swell(x, z, seconds)) else {
        return 0;
    };
    buffer(|b| {
        let Some(out) = b.get_mut(..8) else { return 0 };
        out[0] = s.height;
        out[1..4].copy_from_slice(&s.normal.array());
        out[4..7].copy_from_slice(&s.velocity.array());
        out[7] = s.compression;
        1
    })
}
#[cfg(feature = "stellar")]
#[no_mangle]
pub extern "C" fn set_stellar(enabled: u32) -> u32 {
    effect(enabled, Engine::set_stellar)
}
#[cfg(feature = "satellite")]
#[no_mangle]
pub extern "C" fn set_satellite(enabled: u32) -> u32 {
    effect(enabled, Engine::set_satellite)
}
#[cfg(feature = "canopy")]
#[no_mangle]
pub extern "C" fn set_canopy(enabled: u32) -> u32 {
    effect(enabled, Engine::set_canopy)
}
#[cfg(feature = "aerial")]
#[no_mangle]
pub extern "C" fn set_aerial(enabled: u32) -> u32 {
    effect(enabled, Engine::set_aerial)
}
#[cfg(feature = "exposure")]
#[no_mangle]
pub extern "C" fn set_exposure(enabled: u32) -> u32 {
    match enabled {
        0 => with(|ctx| ctx.set_exposure(None).is_ok() as u32),
        1 => {
            let Some((values, bands)) = buffer(|b| {
                Some((
                    b.get(..10)?.try_into().ok()?,
                    [
                        b.get(10..13)?.try_into().ok()?,
                        b.get(13..16)?.try_into().ok()?,
                        b.get(16..19)?.try_into().ok()?,
                    ],
                ))
            }) else {
                return 0;
            };
            with(|ctx| ctx.set_graded_exposure(Some(values), bands).is_ok() as u32)
        }
        _ => 0,
    }
}
#[cfg(feature = "radiance")]
#[no_mangle]
pub extern "C" fn configure_radiance(
    fixed: u32,
    x: f32,
    y: f32,
    z: f32,
    spacing: f32,
    len: usize,
) -> u32 {
    let anchor = v(x, y, z);
    if fixed > 1 || !anchor.finite() || len > 8 * 1024 * 1024 {
        return 0;
    }
    install_radiance(len, |field, maps| {
        field.configure((fixed == 1).then_some(anchor), spacing, maps)
    })
}
#[cfg(feature = "radiance_stream")]
#[no_mangle]
pub extern "C" fn configure_radiance_stream(spacing: f32, len: usize, limit: u32) -> u32 {
    if len > 8 * 1024 * 1024 {
        return 0;
    }
    install_radiance(len, |field, maps| {
        field.configure_stream(spacing, maps, limit)
    })
}
#[cfg(feature = "radiance_stream")]
#[no_mangle]
pub extern "C" fn radiance_stream_stats() -> u32 {
    with(|ctx| {
        let Some(pair) = ctx.renderer.radiance.region_stats() else {
            return 0;
        };
        buffer(|b| {
            for (dst, s) in b.as_chunks_mut::<18>().0.iter_mut().zip(pair) {
                dst.copy_from_slice(&[
                    s.origin.x,
                    s.origin.y,
                    s.origin.z,
                    s.spacing,
                    s.occupied as f32,
                    s.active as f32,
                    s.limit as f32,
                    s.relit as f32,
                    s.fresh as f32,
                    s.visible as f32,
                    s.queued as f32,
                    s.queued_visible as f32,
                    s.oldest as f32,
                    s.slices as f32,
                    s.rays as f32,
                    s.retained as f32,
                    u32::from(s.scrolled) as f32,
                    u32::from(s.cold) as f32,
                ]);
            }
        });
        1
    })
}
#[cfg(feature = "radiance")]
fn install_radiance(
    len: usize,
    configure: impl FnOnce(&mut crate::radiance::Field, &[u8]) -> Result<(), &'static str>,
) -> u32 {
    buffer(|b| {
        if len > std::mem::size_of_val(b.as_slice()) {
            return 0;
        }
        // The borrowed transfer bytes stay alive through validation. The
        // field owns any data it still needs after this synchronous call.
        let maps = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), len) };
        with(|ctx| {
            if configure(&mut ctx.renderer.radiance, maps).is_err() {
                return 0;
            }
            ctx.renderer.reset = true;
            1
        })
    })
}
#[cfg(feature = "radiance")]
#[no_mangle]
pub extern "C" fn set_radiance(enabled: u32) {
    with(|ctx| {
        let enable = enabled != 0;
        if ctx.renderer.radiance.enabled != enable {
            ctx.renderer.radiance.enabled = enable;
            ctx.renderer.reset = true;
        }
    })
}
#[cfg(feature = "shadow_pages")]
#[no_mangle]
pub extern "C" fn set_shadow_pages(enabled: u32) {
    with(|ctx| {
        let enable = enabled != 0;
        if ctx.renderer.pages_enabled != enable {
            ctx.renderer.pages_enabled = enable;
            ctx.renderer.pages.invalidate();
            ctx.renderer.reset = true;
        }
    })
}
#[cfg(feature = "stable_sun")]
#[no_mangle]
pub extern "C" fn stable_sun(enabled: u32) {
    with(|ctx| {
        ctx.renderer.pages.set_stable_sun(enabled != 0);
        ctx.renderer.reset = true;
    })
}
#[cfg(feature = "stable_sun")]
#[no_mangle]
pub extern "C" fn sun_page_stats() {
    with(|ctx| {
        buffer(|b| {
            let s = ctx.renderer.pages.stability_stats();
            if b.len() < 8 {
                b.resize(8, 0.);
            }
            b[..8].copy_from_slice(&[
                s.enabled as u32 as f32,
                s.near as f32,
                s.far as f32,
                s.missing as f32,
                s.retained as f32,
                s.invalidated as f32,
                s.held_sun as u32 as f32,
                s.sun_error_radians,
            ]);
        })
    })
}
#[cfg(feature = "shadow_feedback")]
#[no_mangle]
pub extern "C" fn set_shadow_feedback(enabled: u32) {
    with(|ctx| ctx.renderer.pages.set_feedback(enabled != 0))
}
#[cfg(feature = "shadow_feedback")]
#[no_mangle]
pub extern "C" fn receive_shadow_feedback(age: u32) -> u32 {
    use crate::shadow_pages::FEEDBACK_WORDS;
    buffer(|b| {
        if b.len() < FEEDBACK_WORDS {
            return 0;
        }
        let words: [u32; FEEDBACK_WORDS] = std::array::from_fn(|i| b[i].to_bits());
        with(|ctx| ctx.renderer.pages.receive_feedback(age, &words) as u32)
    })
}
#[cfg(feature = "tiled_lights")]
#[no_mangle]
pub extern "C" fn set_tiled_lights(enabled: u32) {
    with(|ctx| {
        let grid = &mut ctx.renderer.grid;
        ctx.renderer.reset |= grid.enabled != (enabled != 0);
        grid.enabled = enabled != 0;
    });
}
#[cfg(feature = "tiled_lights")]
#[no_mangle]
pub extern "C" fn set_light_profile(actor: u32, scope: u32, falloff: f32, count: usize) -> u32 {
    buffer(|b| {
        let Some(samples) = b.get(..count) else {
            return 0;
        };
        with(|ctx| {
            let ok = ctx.renderer.grid.profile(actor, scope, falloff, samples);
            ctx.renderer.reset |= ok;
            u32::from(ok)
        })
    })
}
#[cfg(feature = "local_shadows")]
#[no_mangle]
pub extern "C" fn set_local_shadow_budget(pages: u32) -> u32 {
    with(|ctx| ctx.renderer.rect.set_local_shadow_budget(pages).is_ok() as u32)
}
#[cfg(feature = "local_shadows")]
#[no_mangle]
pub extern "C" fn local_shadow_stats() {
    with(|ctx| {
        let s = ctx.renderer.rect.local_stats;
        let words = [
            s.budget,
            s.requested,
            s.resident,
            s.refreshed,
            s.points,
            s.spots,
            s.panels,
            s.skipped,
            s.storage,
            s.tile_size,
        ];
        buffer(|b| {
            if b.len() < words.len() {
                b.resize(words.len(), 0.);
            }
            b[..words.len()].copy_from_slice(&words.map(|n| n as f32));
        })
    })
}
#[cfg(feature = "rect_lights")]
#[no_mangle]
pub extern "C" fn set_rect_lights(enabled: u32, shadows: u32) {
    with(|ctx| {
        let rect = &mut ctx.renderer.rect;
        rect.enabled = enabled != 0;
        rect.shadows = shadows != 0;
        ctx.renderer.reset = true;
    })
}
#[cfg(feature = "surface_cache")]
#[no_mangle]
pub extern "C" fn set_surface_cache(size: usize) -> u32 {
    let ok = buffer(|b| {
        if size > crate::render::cache::MAX_BYTES || size > std::mem::size_of_val(b.as_slice()) {
            return 0;
        }
        let bytes = (size != 0)
            .then(|| unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), size) });
        with(|e| e.set_surface_cache(bytes).is_ok() as u32)
    });
    reset_transfer();
    ok
}
#[cfg(feature = "card_occluders")]
#[no_mangle]
pub extern "C" fn set_surface_occluders(count: usize) -> u32 {
    let mut ids = [0; crate::render::cache::occluders::MAX];
    if count > ids.len() {
        return 0;
    }
    buffer(|b| {
        if count > b.len() {
            return 0;
        }
        for (out, &id) in ids.iter_mut().zip(&b[..count]) {
            if !(1.0..=60000.).contains(&id) || id != id.trunc() {
                return 0;
            }
            *out = id as u32;
        }
        with(|e| e.set_surface_occluders(&ids[..count]).is_ok() as u32)
    })
}
#[cfg(feature = "radiosity")]
#[no_mangle]
pub extern "C" fn set_radiosity(bounces: u32, budget: u32) -> u32 {
    with(|e| e.set_radiosity(bounces, Some(budget)).is_ok() as u32)
}
#[cfg(feature = "transport_links")]
#[no_mangle]
pub extern "C" fn set_transport_links(bytes: u32, lookups: u32) -> u32 {
    with(|e| e.set_transport_links(bytes, lookups).is_ok() as u32)
}
#[cfg(feature = "adaptive_probes")]
#[no_mangle]
pub extern "C" fn set_adaptive_probes(budget: u32) -> u32 {
    with(|e| e.set_adaptive_probes(budget).is_ok() as u32)
}
#[cfg(feature = "surface_cache")]
#[no_mangle]
pub extern "C" fn configure_surface_cache(
    diffuse: f32,
    specular: f32,
    emission: f32,
    view: u32,
) -> u32 {
    let config = crate::render::cache::Config {
        diffuse,
        specular,
        emission,
        view,
    };
    with(|e| e.configure_surface_cache(config).is_ok() as u32)
}
#[cfg(feature = "reflection_maps")]
#[no_mangle]
pub extern "C" fn set_reflection_maps(size: usize, gain: f32) -> u32 {
    let ok = buffer(|b| {
        if size > crate::render::captures::MAX_BYTES || size > std::mem::size_of_val(b.as_slice()) {
            return 0;
        }
        // The GL host copies this borrowed slice synchronously. A zero length
        // is the explicit clear command, never a successful file decode.
        let data = (size != 0)
            .then(|| unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), size) });
        with(|e| e.set_reflection_maps(data, gain).is_ok() as u32)
    });
    // Let the Wasm allocator reuse a potentially 25 MiB staging area now.
    reset_transfer();
    ok
}
#[cfg(any(
    feature = "shadow_pages",
    feature = "radiance",
    feature = "upscale",
    feature = "rect_lights",
    feature = "reflection_maps"
))]
#[no_mangle]
pub extern "C" fn lighting_stats() {
    with(|ctx| {
        buffer(|b| {
            let r = &ctx.renderer;
            b[..28].fill(0.);
            b[0] = r.size[0] as f32;
            b[1] = r.size[1] as f32;
            #[cfg(feature = "radiosity")]
            {
                let s = ctx.radiosity_stats();
                b[52..61].copy_from_slice(&[
                    s.bounces as f32,
                    s.visible as f32,
                    s.rays_per_card as f32,
                    s.budget as f32,
                    s.rows as f32,
                    s.written as f32,
                    s.passes as f32,
                    s.bytes as f32,
                    s.active as u8 as f32,
                ]);
            }
            #[cfg(feature = "adaptive_probes")]
            {
                b[61..64].copy_from_slice(&ctx.adaptive_probe_stats().map(|x| x as f32));
            }
            #[cfg(feature = "transport_links")]
            {
                b[64..74].copy_from_slice(&ctx.transport_link_stats().map(|x| x as f32));
            }
            #[cfg(feature = "surface_cache")]
            {
                let c = ctx.surface_cache_stats();
                b[34..46].copy_from_slice(&[
                    c.cells[0] as f32,
                    c.cells[1] as f32,
                    c.cells[2] as f32,
                    c.cards as f32,
                    c.pitch,
                    c.static_bytes as f32,
                    c.updates as f32,
                    c.relit as u8 as f32,
                    c.probe_size[0] as f32,
                    c.probe_size[1] as f32,
                    c.history as u8 as f32,
                    c.reflections as u8 as f32,
                ]);
            }
            #[cfg(feature = "reflection_maps")]
            {
                let s = ctx.reflection_map_stats();
                b[28..34].copy_from_slice(&[
                    s.count as f32,
                    s.edge as f32,
                    s.gain,
                    s.width as f32,
                    s.height as f32,
                    s.allocated_bytes as f32,
                ]);
            }
            #[cfg(feature = "rect_lights")]
            {
                let s = &r.rect.stats;
                b[24..28].copy_from_slice(&[
                    s.lights as f32,
                    s.resident as f32,
                    s.refreshed as f32,
                    s.tile_size as f32,
                ]);
            }
            #[cfg(feature = "upscale")]
            {
                b[2] = r.display[0] as f32;
                b[3] = r.display[1] as f32;
                b[4] = r.scale() as f32;
                let m = &r.motion.stats;
                b[15..20].copy_from_slice(&[
                    m.tracked as f32,
                    m.moving as f32,
                    m.rejected as f32,
                    m.history as u8 as f32,
                    m.cut as u8 as f32,
                ]);
            }
            #[cfg(feature = "shadow_feedback")]
            {
                let s = r.pages.feedback_stats();
                b[46..52].copy_from_slice(&[
                    s.active as u8 as f32,
                    s.age as f32,
                    s.samples as f32,
                    s.observed as f32,
                    s.missing as f32,
                    s.coverage,
                ]);
            }
            #[cfg(feature = "shadow_pages")]
            if r.pages_enabled {
                let s = &r.pages.stats;
                b[5..11].copy_from_slice(&[
                    s.requested as f32,
                    s.resident as f32,
                    s.hits as f32,
                    s.drawn as f32,
                    s.evicted as f32,
                    s.refreshed as f32,
                ]);
            }
            #[cfg(feature = "radiance")]
            if r.radiance.enabled {
                let s = &r.radiance.stats;
                b[11..15].copy_from_slice(&[
                    s.active as f32,
                    s.occupied as f32,
                    s.updates as f32,
                    s.bytes as f32,
                ]);
                b[20..24].copy_from_slice(&[
                    s.rays as f32,
                    s.pending as f32,
                    s.rasterizations as f32,
                    s.updated as u8 as f32,
                ]);
            }
        })
    });
}
#[cfg(feature = "buoyancy")]
mod boat;
#[cfg(feature = "chaos")]
mod chaos;
#[cfg(feature = "chaos_channels")]
mod chaos_channels;
#[cfg(feature = "chaos_character")]
mod chaos_character;
#[cfg(feature = "chaos_heightfield")]
mod chaos_heightfield;
#[cfg(feature = "chaos_vehicles")]
mod chaos_vehicle;
#[cfg(feature = "checkpoint")]
mod checkpoint;
#[cfg(feature = "virtual_geometry")]
mod geometry;
#[cfg(feature = "partition")]
mod partition;
#[cfg(feature = "city_stream")]
mod city;
#[cfg(feature = "texture_stream")]
mod texture_stream;

#[cfg(feature = "stream_budget")]
mod streaming;

#[cfg(feature = "occlusion")]
#[no_mangle]
pub extern "C" fn set_occlusion(enabled: u32) {
    with(|ctx| ctx.renderer.visibility.set_occlusion(enabled != 0));
}
#[cfg(feature = "occlusion")]
#[no_mangle]
pub extern "C" fn occlusion_stats() {
    with(|ctx| {
        buffer(|b| {
            let s = ctx.renderer.visibility.occlusion_stats();
            let r = s.raster;
            b[..10].copy_from_slice(
                &[
                    s.enabled as u32,
                    r.width,
                    r.height,
                    r.levels,
                    r.covered,
                    r.occluders,
                    s.tested,
                    s.hidden,
                    s.cluster_tests,
                    s.hidden_clusters,
                ]
                .map(|v| v as f32),
            );
        })
    });
}
#[cfg(feature = "weather")]
#[no_mangle]
pub extern "C" fn weather_control(manual: u32, seconds: f32) {
    with(|ctx| {
        let w = &mut ctx.renderer.weather;
        if manual == 0 {
            w.follow_scene();
            w.sync_scene(&ctx.scene.settings);
        } else {
            let conditions = buffer(|b| crate::weather::Conditions {
                rain: b[0],
                wetness: b[1],
                clouds: b[2],
                mist: b[3],
                wind: [b[4], b[5]],
            });
            w.transition(conditions, seconds);
        }
        ctx.renderer.reset |= manual == 0 || seconds <= 0.;
    })
}

#[cfg(feature = "storm_sky")]
#[no_mangle]
pub extern "C" fn set_lightning(azimuth: f32, age: f32, strength: f32) {
    with(|ctx| ctx.renderer.weather.set_lightning(azimuth, age, strength));
}

#[cfg(feature = "weather")]
#[no_mangle]
pub extern "C" fn weather_state() {
    let c = with(|ctx| ctx.renderer.weather.current());
    buffer(|b| {
        b[..6].copy_from_slice(&[c.rain, c.wetness, c.clouds, c.mist, c.wind[0], c.wind[1]])
    });
}
#[cfg(feature = "probes")]
#[no_mangle]
pub extern "C" fn set_probe(active: u32) {
    with(|ctx| {
        let capture = &mut ctx.renderer.probe;
        capture.enabled = active != 0;
        capture.invalidate();
        ctx.renderer.reset = true;
    })
}
#[cfg(feature = "probes")]
#[no_mangle]
pub extern "C" fn probe_stats() {
    let s = with(|ctx| ctx.renderer.probe.stats());
    buffer(|b| {
        b[..7].copy_from_slice(&[
            s.active as u32 as f32,
            s.side as f32,
            s.faces as f32,
            s.triangles as f32,
            s.origin.x,
            s.origin.y,
            s.origin.z,
        ])
    })
}
#[cfg(feature = "horizon_ao")]
#[no_mangle]
pub extern "C" fn set_horizon_ao(radius: f32, strength: f32, thickness: f32, mode: u32) -> u32 {
    use crate::render::horizon::HorizonAO;
    let value = match mode {
        0 => None,
        1 | 2 => Some(HorizonAO {
            radius,
            strength,
            thickness,
            full: mode == 2,
        }),
        _ => return 0,
    };
    with(|e| e.set_horizon_ao(value).is_ok() as u32)
}
#[cfg(feature = "contact_shadows")]
#[no_mangle]
pub extern "C" fn contact_mode(integrated: u32) {
    use crate::render::contact::ContactMode;
    with(|ctx| {
        ctx.set_contact_mode(if integrated != 0 {
            ContactMode::Integrated
        } else {
            ContactMode::Legacy
        })
    });
}
#[cfg(feature = "contact_shadows")]
#[no_mangle]
pub extern "C" fn contact_patches(count: usize) -> u32 {
    use crate::render::contact::{decode, MAX_PATCHES};
    if count > MAX_PATCHES {
        return 0;
    }
    buffer(|b| {
        let Some(rows) = b.get(..9 * count) else {
            return 0;
        };
        let patches: Vec<_> = rows.chunks_exact(9).map(decode).collect();
        with(|ctx| ctx.set_contact_patches(&patches).is_ok() as u32)
    })
}
#[cfg(feature = "contact_shadows")]
#[no_mangle]
pub extern "C" fn contact_stats() {
    use crate::render::contact::{ContactMode, SLOTS};
    with(|ctx| {
        let s = ctx.contact_stats();
        let integrated = ctx.renderer.contact.mode == ContactMode::Integrated;
        buffer(|b| {
            b[..10].copy_from_slice(
                &[
                    s.marked,
                    s.submitted,
                    s.rejected,
                    s.distant,
                    s.offscreen,
                    s.overflow,
                    s.active,
                    SLOTS as u32,
                    integrated as u32,
                    ctx.renderer.contacts_enabled as u32,
                ]
                .map(|n| n as f32),
            )
        });
    });
}
#[cfg(feature = "contact_shadows")]
#[no_mangle]
pub extern "C" fn set_contact_shadows(active: u32) {
    with(|ctx| {
        ctx.renderer.contacts_enabled = active != 0;
        ctx.renderer.reset = true;
    })
}
#[cfg(feature = "surfaces")]
#[no_mangle]
pub extern "C" fn illumination(
    enabled: u32,
    sr: f32,
    sg: f32,
    sb: f32,
    r: f32,
    g: f32,
    b: f32,
) -> bool {
    if ![sr, sg, sb, r, g, b]
        .iter()
        .all(|c| (0.0..=16.0).contains(c))
    {
        return false;
    }
    with(|ctx| {
        ctx.renderer.illumination = (enabled != 0).then_some([v(sr, sg, sb), v(r, g, b)]);
        ctx.renderer.reset = true;
    });
    true
}
#[cfg(feature = "surfaces")]
#[no_mangle]
pub extern "C" fn surface_table(len: usize) -> usize {
    buffer(|b| {
        let Some(table) = b.get(..len).and_then(crate::surfaces::table) else {
            return 0;
        };
        let n = table.len();
        *b = table;
        n
    })
}
#[cfg(feature = "instancing")]
#[no_mangle]
pub extern "C" fn set_instances(len: usize) -> u32 {
    with(|ctx| {
        let ok = buffer(|b| {
            b.get(..len)
                .is_some_and(|s| ctx.renderer.visibility.set_instances(s).is_ok())
        });
        if ok {
            ctx.renderer.invalidate();
        }
        u32::from(ok)
    })
}

#[cfg(feature = "instancing")]
#[no_mangle]
pub extern "C" fn load_detail(first: u32, tier: u32, length: usize) -> u32 {
    let level = buffer(|b| {
        if length > crate::level::MAX_BYTES || length > b.len() * 4 {
            return None;
        }
        // Decode while the borrowed transfer buffer is live.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), length) };
        let level = crate::level::Level::decode(bytes).ok()?;
        level.scene.actors.is_empty().then_some(level)
    });
    let Some(level) = level else {
        return 0;
    };
    with(|ctx| {
        if ctx
            .renderer
            .visibility
            .add_detail(first, tier, &level.meshes)
            .is_err()
        {
            return 0;
        }
        ctx.renderer.invalidate();
        buffer(|b| *b = vec![0.; 256]);
        1
    })
}
