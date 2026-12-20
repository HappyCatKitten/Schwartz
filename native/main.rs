#[cfg(feature = "gameplay")]
mod hud;
#[cfg(feature = "partition")]
mod partition;
#[cfg(feature = "audio")]
mod sound;
#[cfg(feature = "texture_stream")]
mod texture_stream;
#[cfg(all(windows, any(feature = "textures", feature = "skies")))]
#[path = "windows/webp_notice.rs"]
mod webp_notice;
mod window;

use schwartz::engine::{benchmark_pose, Engine};
use schwartz::gpu::host as gl;
#[cfg(feature = "gameplay")]
use schwartz::player::Input;
#[cfg(not(feature = "gameplay"))]
use schwartz::scene::Camera;
use schwartz::scene::Scene;
use std::io::{BufWriter, Write};
#[cfg(feature = "audio")]
use std::sync::Arc;
use std::time::{Duration, Instant};
use window::{Headless, Window};

const QUALITY: [&str; 4] = ["Low", "Medium", "High", "Ultra"];
// The shader IDs are stable even when an optional pass is absent.
const VIEWS: &[(u32, &str)] = &[
    (0, "Lit"),
    (1, "Albedo"),
    (2, "Normals"),
    #[cfg(feature = "indirect")]
    (3, "Ambient occlusion"),
    #[cfg(feature = "indirect")]
    (4, "Indirect light"),
    (5, "Depth"),
    #[cfg(feature = "shadows")]
    (6, "Sun visibility"),
    (7, "Roughness and metal"),
];

// Slot 3 denotes a user-supplied scene. Replaying it must retain its meshes.
fn world_index(scene: &Scene) -> usize {
    match scene.preset {
        #[cfg(feature = "worlds")]
        Some(id @ (0 | 1 | 2 | 4)) => id as usize,
        _ => 3,
    }
}

fn world_name(level: usize) -> &'static str {
    match level {
        #[cfg(feature = "worlds")]
        0 => "Sunken Relay",
        #[cfg(feature = "worlds")]
        1 => "Red Canyon",
        #[cfg(feature = "worlds")]
        2 => "Physics Range",
        #[cfg(feature = "worlds")]
        4 => "Aurora Run",
        _ => "Custom world",
    }
}

#[derive(Clone, Copy, Default)]
struct Caption {
    title: &'static str,
    objective: &'static str,
}

impl Caption {
    // A numeric world switch leaves a bundled game and its instructions.
    fn for_scene(self, scene: &Scene) -> Self {
        let level = world_index(scene);
        if level == 3 && !self.title.is_empty() {
            return self;
        }
        Self {
            title: world_name(level),
            objective: "",
        }
    }

    #[cfg(feature = "levels")]
    fn bundled() -> Self {
        let title = schwartz::BUNDLED_TITLE.trim();
        Self {
            title: if title.is_empty() {
                world_name(3)
            } else {
                title
            },
            objective: schwartz::BUNDLED_OBJECTIVE.trim(),
        }
    }
}

fn version() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    format!(
        "Schwartz Engine {}  |  {os} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    )
}

fn help() -> String {
    [
        &version(),
        "Usage: schwartz-player [options]",
        "  --version                       Show player version and platform",
        #[cfg(all(windows, any(feature = "textures", feature = "skies")))]
        "  --licenses                      Show the embedded WebP decoder notices",
        "  --modules                       List compiled modules and exit",
        #[cfg(feature = "worlds")]
        "  --scene relay|canyon|range|aurora   Choose the world",
        #[cfg(feature = "levels")]
        "  --level file.scw                Load a Schwartz level",
        #[cfg(feature = "models")]
        "  --model file.glb                Display a GLB or OBJ in free flight",
        #[cfg(feature = "partition")]
        partition::HELP,
        #[cfg(feature = "texture_stream")]
        texture_stream::HELP,
        #[cfg(feature = "virtual_geometry")]
        "  --virtual N=file.scmesh         Stream detail for custom mesh slot N",
        #[cfg(feature = "virtual_geometry")]
        "  --error-px float                Maximum projected deviation target in pixels",
        #[cfg(feature = "virtual_geometry")]
        "  --mesh-pages count              Resident page limit including coarse pages",
        #[cfg(feature = "virtual_geometry")]
        "  --mesh-triangles count          Target triangles for streamed surfaces",
        #[cfg(feature = "virtual_geometry")]
        "  --cluster-colors                Colour each displayed virtual mesh page",
        #[cfg(feature = "upscale")]
        "  --scale 50..100                 Internal shading resolution in percent",
        #[cfg(feature = "radiance")]
        "  --no-radiance                   Disable world-space lighting",
        #[cfg(feature = "reflection_maps")]
        "  --reflection-maps file.scre     Load local reflections for this scene",
        #[cfg(feature = "surface_cache")]
        "  --surface-cache cards.bin       Trace against a static SCCARDS1 capture",
        #[cfg(feature = "radiosity")]
        "  --radiosity 0..4                Extra diffuse bounces on surface cards",
        #[cfg(feature = "shadow_pages")]
        "  --no-pages                      Use the baseline cascaded shadows",
        #[cfg(feature = "weather")]
        "  --weather R,W,C,M,X,Z           Rain, wetness, clouds, mist (0–1) and wind X/Z (m/s)",
        "  --quality 0|1|2|3               Performance through Ultra",
        #[cfg(feature = "occlusion")]
        "  --no-occlusion                  Disable primary visibility tests behind opaque objects",
        "  --size 1280x720                 Set framebuffer dimensions",
        #[cfg(not(windows))]
        "  --headless                      Render offscreen using EGL",
        #[cfg(windows)]
        "  --headless                      Render offscreen with a hidden WGL context",
        "  --frames N                      Exit after N frames",
        #[cfg(feature = "checkpoint")]
        "  --load-save file.scsave         Resume a checkpoint from this game",
        #[cfg(feature = "checkpoint")]
        "  --save-on-exit file.scsave      Write a new checkpoint on clean exit",
        "  --capture file.ppm              Save the last frame",
        "  --benchmark                     Time a repeatable camera path",
        #[cfg(feature = "gameplay")]
        "  --fly                           Start at the scenic camera",
        #[cfg(feature = "gameplay")]
        "  --reduced-motion                Disable cosmetic head motion",
        #[cfg(feature = "audio")]
        "  --mute                          Start with sound off",
        "",
        "Click to look or use the arrow keys. WASD moves and Q/E change altitude in flight.",
        #[cfg(feature = "gameplay")]
        "Shift to sprint, Space to jump, click again or press X to throw.",
        #[cfg(feature = "gameplay")]
        "F toggles flight, R respawns, H toggles the HUD, P pauses and shows controls.",
        #[cfg(not(feature = "gameplay"))]
        "Shift flies faster, R restores the starting view, P pauses or resumes.",
        #[cfg(all(feature = "gameplay", feature = "worlds"))]
        "After a win, Enter advances and R replays. E resets a cleared range on foot.",
        #[cfg(all(feature = "gameplay", not(feature = "worlds")))]
        "After a win, Enter or R replays the level.",
        #[cfg(feature = "worlds")]
        "1/2/3/4 switch worlds.",
        #[cfg(feature = "audio")]
        "M toggles sound.",
        #[cfg(feature = "taa")]
        "T toggles temporal anti-aliasing (TAA).",
        "V switches debug view, G cycles quality, F11 toggles fullscreen.",
        "Escape releases the cursor and pauses. Escape with a free cursor quits.",
    ]
    .join("\n")
}

#[cfg(feature = "levels")]
enum Asset {
    Level(String),
    #[cfg(feature = "models")]
    Model(String),
}

#[cfg(feature = "levels")]
impl Asset {
    #[cfg(feature = "models")]
    fn model(bytes: &[u8]) -> Result<schwartz::level::Level, String> {
        schwartz::level::Level::showcase(schwartz::level::read_model(bytes)?)
    }

    fn load(&self) -> Result<Engine, String> {
        use schwartz::level::{Level, MAX_BYTES};
        use std::io::Read;

        fn read(path: &str) -> Result<Vec<u8>, String> {
            let file = std::fs::File::open(path).map_err(|e| format!("{path} {e}"))?;
            let mut bytes = Vec::new();
            file.take(MAX_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > MAX_BYTES {
                return Err(format!("{path} exceeds the 64 MiB input limit"));
            }
            Ok(bytes)
        }

        let level = match self {
            Self::Level(path) => Level::decode(&read(path)?)?,
            #[cfg(feature = "models")]
            Self::Model(path) => Self::model(&read(path)?)?,
        };
        Ok(level.into_engine())
    }
}

struct Config {
    scene: Option<u32>,
    #[cfg(feature = "levels")]
    asset: Option<Asset>,
    quality: u32,
    #[cfg(feature = "weather")]
    weather: Option<schwartz::weather::Conditions>,
    #[cfg(feature = "partition")]
    partition: partition::Options,
    #[cfg(feature = "texture_stream")]
    texture: texture_stream::Options,
    #[cfg(feature = "virtual_geometry")]
    geometry: Vec<(u32, String)>,
    #[cfg(feature = "virtual_geometry")]
    budget: schwartz::virtual_geometry::Budget,
    #[cfg(feature = "virtual_geometry")]
    cluster_colors: bool,
    #[cfg(feature = "upscale")]
    scale: u32,
    #[cfg(feature = "radiance")]
    radiance: bool,
    #[cfg(feature = "reflection_maps")]
    reflection_maps: Option<String>,
    #[cfg(feature = "surface_cache")]
    surface_cache: Option<String>,
    #[cfg(feature = "radiosity")]
    radiosity: u32,
    #[cfg(feature = "shadow_pages")]
    pages: bool,
    width: i32,
    height: i32,
    #[cfg(feature = "occlusion")]
    occlusion: bool,
    headless: bool,
    frames: u32,
    capture: Option<String>,
    #[cfg(feature = "checkpoint")]
    load_save: Option<String>,
    #[cfg(feature = "checkpoint")]
    save_on_exit: Option<String>,
    #[cfg(feature = "gameplay")]
    fly: bool,
    #[cfg(feature = "gameplay")]
    reduced_motion: bool,
    benchmark: bool,
    #[cfg(feature = "audio")]
    mute: bool,
}

impl Config {
    fn launch(&self) -> Result<(Engine, Caption), String> {
        #[cfg(feature = "levels")]
        if let Some(asset) = &self.asset {
            return Ok((asset.load()?, Caption::default()));
        } else if self.scene.is_none() {
            if let Some(bytes) = schwartz::BUNDLED_LEVEL {
                let level = schwartz::level::Level::decode(bytes)?;
                return Ok((level.into_engine(), Caption::bundled()));
            }
            #[cfg(feature = "models")]
            if let Some(bytes) = schwartz::BUNDLED_MODEL {
                return Ok((Asset::model(bytes)?.into_engine(), Caption::bundled()));
            }
        }
        let scene = Scene::new(self.scene.unwrap_or_default());
        Ok((Engine::new(scene), Caption::default()))
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Config, String> {
    let mut c = Config {
        scene: None,
        #[cfg(feature = "levels")]
        asset: None,
        quality: 2,
        #[cfg(feature = "weather")]
        weather: None,
        #[cfg(feature = "partition")]
        partition: Default::default(),
        #[cfg(feature = "texture_stream")]
        texture: Default::default(),
        #[cfg(feature = "virtual_geometry")]
        geometry: Vec::new(),
        #[cfg(feature = "virtual_geometry")]
        budget: Default::default(),
        #[cfg(feature = "virtual_geometry")]
        cluster_colors: false,
        #[cfg(feature = "upscale")]
        scale: 75,
        #[cfg(feature = "radiance")]
        radiance: true,
        #[cfg(feature = "reflection_maps")]
        reflection_maps: None,
        #[cfg(feature = "surface_cache")]
        surface_cache: None,
        #[cfg(feature = "radiosity")]
        radiosity: 0,
        #[cfg(feature = "shadow_pages")]
        pages: true,
        width: 1280,
        height: 720,
        #[cfg(feature = "occlusion")]
        occlusion: true,
        headless: false,
        frames: 0,
        capture: None,
        #[cfg(feature = "checkpoint")]
        load_save: None,
        #[cfg(feature = "checkpoint")]
        save_on_exit: None,
        #[cfg(feature = "gameplay")]
        fly: false,
        #[cfg(feature = "gameplay")]
        reduced_motion: false,
        benchmark: false,
        #[cfg(feature = "audio")]
        mute: false,
    };
    while let Some(arg) = args.next() {
        let mut next = || {
            args.next()
                .ok_or_else(|| format!("Missing value for {arg}"))
        };
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{}", help());
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("{}", version());
                std::process::exit(0);
            }
            #[cfg(all(windows, any(feature = "textures", feature = "skies")))]
            "--licenses" => {
                print!("{}", webp_notice::NOTICE);
                std::process::exit(0);
            }
            "--modules" => {
                println!("{}", schwartz::MODULES);
                std::process::exit(0);
            }
            #[cfg(feature = "levels")]
            "--level" => c.asset = Some(Asset::Level(next()?)),
            #[cfg(feature = "models")]
            "--model" => c.asset = Some(Asset::Model(next()?)),
            #[cfg(feature = "texture_stream")]
            "--texture" | "--texture-pages" | "--texture-requests" => {
                c.texture.set(&arg, next()?)?
            }
            #[cfg(feature = "partition")]
            "--partition" | "--cell-near" | "--cell-far" | "--cell-limit" | "--cell-requests" => {
                c.partition.set(&arg, next()?)?;
            }
            #[cfg(feature = "worlds")]
            "--scene" => {
                c.scene = Some(match next()?.as_str() {
                    "relay" => 0,
                    "canyon" => 1,
                    "range" => 2,
                    "aurora" => 4,
                    _ => return Err("Unknown scene".into()),
                })
            }
            #[cfg(feature = "virtual_geometry")]
            "--virtual" => {
                let pair = next()?;
                let (s, p) = pair.split_once('=').ok_or("Expected N=file.scmesh")?;
                let index = s
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n < 256)
                    .ok_or("Mesh slot should be 0 to 255")?;
                if p.is_empty() || c.geometry.iter().any(|(s, _)| *s == index) {
                    return Err("Specify a unique virtual mesh and slot".into());
                }
                c.geometry.push((index, p.to_owned()));
            }
            #[cfg(feature = "virtual_geometry")]
            "--error-px" => {
                c.budget.error_px = next()?.parse().map_err(|_| "Expected pixel threshold")?
            }
            #[cfg(feature = "virtual_geometry")]
            "--mesh-pages" => {
                c.budget.pages = next()?.parse().map_err(|_| "Expected page count")?
            }
            #[cfg(feature = "virtual_geometry")]
            "--mesh-triangles" => {
                c.budget.triangles = next()?.parse().map_err(|_| "Expected triangle count")?
            }
            #[cfg(feature = "virtual_geometry")]
            "--cluster-colors" => c.cluster_colors = true,
            #[cfg(feature = "upscale")]
            "--scale" => {
                c.scale = next()?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (50..=100).contains(n))
                    .ok_or("Expected scale from 50 to 100")?
            }
            #[cfg(feature = "radiance")]
            "--no-radiance" => c.radiance = false,
            #[cfg(feature = "reflection_maps")]
            "--reflection-maps" => c.reflection_maps = Some(next()?),
            #[cfg(feature = "surface_cache")]
            "--surface-cache" => c.surface_cache = Some(next()?),
            #[cfg(feature = "radiosity")]
            "--radiosity" => {
                c.radiosity = next()?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n <= 4)
                    .ok_or("Expected radiosity 0 to 4")?
            }
            #[cfg(feature = "shadow_pages")]
            "--no-pages" => c.pages = false,
            #[cfg(feature = "weather")]
            "--weather" => {
                let err = "Expected rain,wetness,clouds,mist (0–1),windX,windZ (−32…32 m/s)";
                let args = next()?;
                let [rain, wetness, clouds, mist, x, z]: [f32; 6] = args
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| err)?
                    .try_into()
                    .map_err(|_| err)?;
                let weather = schwartz::weather::Conditions {
                    rain,
                    wetness,
                    clouds,
                    mist,
                    wind: [x, z],
                };
                if weather.sanitized() != weather {
                    return Err(err.into());
                }
                c.weather = Some(weather);
            }
            "--quality" => {
                c.quality = next()?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n < 4)
                    .ok_or("Expected quality 0 to 3")?
            }
            "--size" => {
                let text = next()?;
                let (w, h) = text.split_once('x').ok_or("Expected width x height")?;
                let parse = |s: &str| {
                    s.parse::<i32>()
                        .ok()
                        .filter(|i| (32..=8192).contains(i))
                        .ok_or("Size outside 32..8192")
                };
                c.width = parse(w)?;
                c.height = parse(h)?;
            }
            "--frames" => {
                c.frames = next()?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or("Expected a positive frame count")?
            }
            "--capture" => c.capture = Some(next()?),
            #[cfg(feature = "checkpoint")]
            "--load-save" => c.load_save = Some(next()?),
            #[cfg(feature = "checkpoint")]
            "--save-on-exit" => c.save_on_exit = Some(next()?),
            #[cfg(feature = "occlusion")]
            "--no-occlusion" => c.occlusion = false,
            "--headless" => c.headless = true,
            "--benchmark" => c.benchmark = true,
            #[cfg(feature = "gameplay")]
            "--fly" => c.fly = true,
            #[cfg(feature = "gameplay")]
            "--reduced-motion" => c.reduced_motion = true,
            #[cfg(feature = "audio")]
            "--mute" => c.mute = true,
            _ => return Err(format!("Unknown option {arg}")),
        }
    }
    #[cfg(feature = "partition")]
    c.partition.budget.validate()?;
    #[cfg(feature = "texture_stream")]
    c.texture.validate()?;
    #[cfg(feature = "checkpoint")]
    {
        if c.benchmark && (c.load_save.is_some() || c.save_on_exit.is_some()) {
            return Err("Checkpoints require gameplay, outside benchmark mode".into());
        }
        if c.fly && c.load_save.is_some() {
            return Err("A checkpoint restores its own flight mode".into());
        }
        if let Some(path) = &c.capture {
            if c.load_save.as_ref() == Some(path) || c.save_on_exit.as_ref() == Some(path) {
                return Err("Choose separate paths for frames and saved games".into());
            }
        }
    }
    if c.frames == 0 && c.benchmark {
        c.frames = 360;
    }
    if c.frames == 0 && (c.headless || c.capture.is_some()) {
        c.frames = 16;
    }
    Ok(c)
}
fn save(path: &str) -> std::io::Result<()> {
    let (w, h, data) = gl::readback();
    let mut file = BufWriter::new(std::fs::File::create(path)?);
    write!(file, "P6\n{w} {h}\n255\n")?;
    for row in data.chunks_exact(w as usize * 4).rev() {
        for p in row.as_chunks::<4>().0 {
            file.write_all(&p[..3])?;
        }
    }
    file.flush()
}
fn movement(w: &Window, engine: &mut Engine, dt: f32) {
    let c = engine.camera();
    let dir = |a, b| f32::from(w.key(a)) - f32::from(w.key(b));
    let arrows = |a, b| f32::from(w.down.contains(&a)) - f32::from(w.down.contains(&b));
    let yaw = c.yaw + w.dx as f32 * 0.0026 + arrows(0xff53, 0xff51) * dt * 1.5;
    let pitch =
        (c.pitch - w.dy as f32 * 0.0026 + arrows(0xff52, 0xff54) * dt * 1.5).clamp(-1.555, 1.555);
    let strafe = dir(b'd', b'a');
    let forward = dir(b'w', b's');
    let rise = dir(b'e', b'q');
    let sprint = w.down.contains(&0xffe1) || w.down.contains(&0xffe2);

    #[cfg(feature = "gameplay")]
    {
        engine.input = Input {
            yaw,
            pitch,
            strafe,
            forward,
            rise,
            sprint,
            jump: w.tap(b' '),
            interact: w.tap(b'e'),
            throw_ball: w.fire || w.tap(b'x'),
            respawn: w.tap(b'r'),
            fly_toggle: w.tap(b'f'),
        };
    }
    #[cfg(not(feature = "gameplay"))]
    {
        let camera = &mut engine.scene.camera;
        camera.yaw = yaw;
        camera.pitch = pitch;
        let [right, _, back] = camera.axes();
        let delta = right * strafe - back * forward + schwartz::math::Y * rise;
        let speed = if sprint { 18. } else { 5. };
        camera.pos += delta * (speed * dt / delta.len().max(1.));
    }
}

struct Desktop {
    #[cfg(feature = "gameplay")]
    hud: hud::Hud,
    #[cfg(not(feature = "gameplay"))]
    home: Camera,
    #[cfg(feature = "audio")]
    audio: Option<Arc<sound::Audio>>,
    #[cfg(feature = "audio")]
    muted: bool,
    resume_lock: bool,
}

impl Config {
    fn desktop(&self, engine: &Engine) -> Result<Desktop, String> {
        Ok(Desktop {
            #[cfg(feature = "gameplay")]
            hud: {
                let mut hud = hud::Hud::new()?;
                hud.reset(world_index(&engine.scene));
                hud
            },
            #[cfg(not(feature = "gameplay"))]
            home: engine.camera(),
            #[cfg(feature = "audio")]
            audio: (!self.mute).then(sound::Audio::start),
            #[cfg(feature = "audio")]
            muted: self.mute,
            resume_lock: false,
        })
    }
}

#[cfg(any(feature = "worlds", feature = "gameplay"))]
fn selection(w: &Window, _engine: &Engine) -> Option<u32> {
    #[cfg(feature = "worlds")]
    if let Some(k) = (0..4).find(|k| w.tap(b'1' + *k)) {
        return Some([0, 1, 2, 4][k as usize]);
    }
    #[cfg(feature = "gameplay")]
    if _engine
        .game
        .as_ref()
        .is_some_and(|game| game.state.completed)
    {
        let level = world_index(&_engine.scene);
        if w.pressed.contains(&0xff0d) || w.pressed.contains(&0xff8d) {
            return Some(hud::next(level) as u32);
        }
        if w.tap(b'r') {
            return Some(level as u32);
        }
    }
    None
}

impl Desktop {
    fn notify(&mut self, message: &'static str) {
        #[cfg(feature = "gameplay")]
        self.hud.notify(message);
        #[cfg(not(feature = "gameplay"))]
        println!("{message}");
    }

    fn controls(&mut self, w: &mut Window, e: &mut Engine, dt: f32) {
        #[cfg(any(feature = "worlds", feature = "gameplay"))]
        if let Some(world) = selection(w, e) {
            #[cfg(feature = "worlds")]
            if world_index(&e.scene) != world as usize || !cfg!(feature = "gameplay") {
                e.load(Scene::new(world));
            }
            #[cfg(feature = "gameplay")]
            {
                e.start(false);
                self.hud.reset(world as usize);
            }
            #[cfg(not(feature = "gameplay"))]
            {
                self.home = e.camera();
            }
            if self.resume_lock {
                w.pointer(true);
            }
            self.resume_lock = false;
            return;
        }
        if w.pressed.contains(&0xffc8) {
            w.toggle_fullscreen();
        }
        #[cfg(feature = "gameplay")]
        if w.tap(b'h') {
            self.hud.visible = !self.hud.visible;
        }
        #[cfg(feature = "audio")]
        if w.tap(b'm') {
            self.muted = !self.muted;
            if !self.muted && self.audio.is_none() {
                self.audio = Some(sound::Audio::start());
            }
            self.notify(if self.muted { "Sound off" } else { "Sound on" });
        }
        if w.tap(b'g') {
            e.options.quality = (e.options.quality + 1) % 4;
            self.notify(QUALITY[e.options.quality as usize]);
        }
        if w.tap(b'v') {
            let &(id, label) = VIEWS
                .iter()
                .find(|&&(id, _)| id > e.options.debug)
                .unwrap_or(&VIEWS[0]);
            e.options.debug = id;
            e.renderer.reset = true;
            self.notify(label);
        }
        #[cfg(feature = "taa")]
        if w.tap(b't') {
            e.options.taa = !e.options.taa;
            e.renderer.reset = true;
            self.notify(if e.options.taa {
                "Anti-aliasing on"
            } else {
                "Anti-aliasing off"
            });
        }
        let escaped = w.pressed.contains(&0xff1b);
        if !e.paused && (w.tap(b'p') || w.focus_lost || escaped) {
            self.resume_lock = w.locked || escaped;
            w.pointer(false);
            e.paused = true;
            return;
        }
        if e.paused {
            if !w.tap(b'p') && !w.clicked {
                return;
            }
            if self.resume_lock {
                w.pointer(true);
            }
            self.resume_lock = false;
            e.paused = false;
        }
        if w.tap(b'r') {
            #[cfg(feature = "gameplay")]
            self.notify("Respawned");
            #[cfg(not(feature = "gameplay"))]
            {
                e.scene.camera = self.home;
                e.renderer.reset = true;
                return;
            }
        }
        movement(w, e, dt);
    }
    #[cfg(feature = "audio")]
    fn update_audio(&mut self, e: &Engine) {
        if let Some(audio) = &self.audio {
            if audio.unavailable() {
                self.audio = None;
                self.muted = true;
                self.notify("Audio unavailable");
            } else {
                let mut state = schwartz::audio::SoundState::from_engine(e);
                state.muted |= self.muted;
                audio.update(state);
            }
        }
    }
}
#[cfg(feature = "audio")]
impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(audio) = &self.audio {
            audio.stop();
        }
    }
}

fn title(e: &Engine, w: &Window, fps: f64, caption: Caption) -> String {
    #[cfg(feature = "gameplay")]
    let level = world_index(&e.scene);
    let caption = caption.for_scene(&e.scene);
    let quality = QUALITY[e.options.quality as usize];
    let mut name = format!("Schwartz Engine | {}", caption.title);
    if !caption.objective.is_empty() {
        name.push_str(" | ");
        name.push_str(caption.objective);
    }
    #[cfg(feature = "gameplay")]
    if let Some(g) = &e.game {
        let state = g.state;
        let status = if e.paused {
            "Paused - P to resume".into()
        } else if state.completed {
            hud::win_label(level).to_owned()
        } else if g.course {
            format!(
                "Checkpoints {}/{}   {:.1} s",
                state.collected,
                state.total,
                g.elapsed()
            )
        } else if g.player.flying {
            "Free flight".into()
        } else if !state.has_goal && state.total == 0 {
            "Explore".into()
        } else if state.collected == state.total {
            "Reach the gate".into()
        } else {
            let unit = if level == 2 { "Targets" } else { "Power cells" };
            format!("{unit} {}/{}", state.collected, state.total)
        };
        name.push_str(&format!(" | {status}"));
        if !w.locked && !e.paused {
            name.push_str(" | Click to look");
        }
    }
    #[cfg(not(feature = "gameplay"))]
    name.push_str(if e.paused {
        " | Paused - P to resume"
    } else if w.locked {
        " | Free flight"
    } else {
        " | Click to look"
    });
    format!("{name} | {fps:.0} fps | {quality}")
}
fn run() -> Result<(), String> {
    let c = parse(std::env::args().skip(1))?;
    let _offscreen = if c.headless {
        Some(Headless::new(c.width, c.height)?)
    } else {
        None
    };
    let mut window = if c.headless {
        None
    } else {
        Some(Window::new(c.width, c.height)?)
    };
    gl::init(c.width, c.height);
    #[cfg(windows)]
    if c.headless {
        gl::offscreen()?;
    }
    let (mut e, caption) = c.launch()?;
    #[cfg(feature = "partition")]
    c.mount_partition(&mut e)?;
    #[cfg(feature = "texture_stream")]
    c.mount_texture(&mut e)?;
    #[cfg(feature = "virtual_geometry")]
    {
        e.renderer
            .visibility
            .virtual_geometry
            .set_budget(c.budget)?;
        e.renderer.visibility.virtual_geometry.debug_clusters = c.cluster_colors;
        #[cfg(feature = "levels")]
        if c.asset.is_none() && c.scene.is_none() {
            for &(slot, bytes, filename) in schwartz::BUNDLED_VIRTUAL {
                if c.geometry.iter().any(|(i, _)| *i == slot) {
                    continue;
                }
                let asset = if let Some(b) = bytes {
                    schwartz::virtual_geometry::Asset::embedded(b)?
                } else {
                    let path = std::env::current_exe()
                        .map_err(|e| e.to_string())?
                        .with_file_name(filename);
                    schwartz::virtual_geometry::Asset::open(path)?
                };
                e.mount_geometry(slot, asset)?;
            }
        }
        for (index, path) in &c.geometry {
            if !e
                .scene
                .actors
                .iter()
                .any(|a| a.kind == schwartz::scene::kind::CUSTOM + *index)
            {
                return Err(format!(
                    "Level does not contain a matching actor for slot {index}"
                ));
            }
            e.mount_geometry(*index, schwartz::virtual_geometry::Asset::open(path)?)?;
        }
    }
    if !caption.title.is_empty() {
        println!("{}", caption.title);
        if !caption.objective.is_empty() {
            println!("{}", caption.objective);
        }
    }
    e.options.width = c.width as u32;
    e.options.height = c.height as u32;
    #[cfg(feature = "weather")]
    if let Some(value) = c.weather {
        e.renderer.weather.set(value);
    }
    e.options.quality = c.quality;
    #[cfg(feature = "surface_cache")]
    if let Some(path) = &c.surface_cache {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|why| format!("{path} {why}"))?
            .take(schwartz::render::cache::MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|why| format!("{path} {why}"))?;
        e.set_surface_cache(Some(&bytes))
            .map_err(|why| format!("{path} {why}"))?;
        let s = e.surface_cache_stats();
        println!(
            "Loaded {} surface cards at {} m in {} bytes",
            s.cards, s.pitch, s.static_bytes
        );
    }
    #[cfg(feature = "radiosity")]
    if c.radiosity != 0 {
        if c.surface_cache.is_none() {
            return Err("Radiosity requires --surface-cache".into());
        }
        e.set_radiosity(c.radiosity, None)?;
    }
    #[cfg(feature = "reflection_maps")]
    if let Some(path) = &c.reflection_maps {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|why| format!("{path} {why}"))?
            .take(schwartz::render::captures::MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|why| format!("{path} {why}"))?;
        e.set_reflection_maps(Some(&bytes), 1.)
            .map_err(|why| format!("{path} {why}"))?;
        let stats = e.reflection_map_stats();
        println!(
            "Loaded {} reflection maps in a {}×{} atlas ({} bytes)",
            stats.count, stats.width, stats.height, stats.allocated_bytes
        );
    }
    #[cfg(feature = "upscale")]
    e.renderer.set_scale(c.scale);
    #[cfg(feature = "occlusion")]
    e.renderer.visibility.set_occlusion(c.occlusion);
    #[cfg(feature = "radiance")]
    {
        e.renderer.radiance.enabled = c.radiance;
    }
    #[cfg(feature = "shadow_pages")]
    {
        e.renderer.pages_enabled = c.pages;
    }
    #[cfg(feature = "gameplay")]
    {
        e.reduced_motion = c.reduced_motion;
    }
    let start_pose = e.scene.camera;
    #[cfg(feature = "gameplay")]
    if !c.benchmark && (!c.headless || c.fly) {
        e.start(c.fly);
    }
    #[cfg(feature = "checkpoint")]
    let extra = if let Some(path) = &c.load_save {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|why| format!("{path} {why}"))?
            .take(schwartz::checkpoint::MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|why| why.to_string())?;
        let user = e.load_checkpoint(&bytes)?;
        println!(
            "Restored {} checkpoint bytes with {} bytes of game data",
            bytes.len(),
            user.len()
        );
        user
    } else {
        if c.save_on_exit.is_some() && !e.playing() {
            e.start(false);
        }
        Vec::new()
    };
    if window.is_some() {
        println!("{}", help());
    }
    if c.benchmark {
        for _ in 0..10 {
            e.draw();
        }
        gl::sync();
    }
    // Benchmark and headless captures always contain the renderer output only.
    let mut desktop = if c.headless || c.benchmark {
        None
    } else {
        Some(c.desktop(&e)?)
    };
    if let Some(w) = &window {
        w.title(&title(&e, w, 0., caption));
    }
    let started = Instant::now();
    let mut last = started;
    let mut frames = 0;
    let mut window_frames = 0;
    let mut title_time = started;
    let mut cpu_ms = 0.;
    let mut samples = Vec::new();
    loop {
        let now = Instant::now();
        let delta = if c.headless || c.benchmark {
            1. / 60.
        } else {
            (now - last).as_secs_f32().min(0.1)
        };
        last = now;
        if let Some(w) = &mut window {
            if !w.poll() {
                break;
            }
            gl::resize(w.width, w.height);
            e.options.width = w.width as u32;
            e.options.height = w.height as u32;
            if let Some(app) = &mut desktop {
                app.controls(w, &mut e, delta);
            }
        }
        if c.benchmark {
            e.scene.camera = benchmark_pose(start_pose, frames as f32 / c.frames as f32);
        }
        e.tick(delta);
        e.draw();
        #[cfg(feature = "audio")]
        if let Some(app) = &mut desktop {
            app.update_audio(&e);
        }
        #[cfg(feature = "gameplay")]
        if let (Some(app), Some(w)) = (&mut desktop, &window) {
            app.hud.draw(
                &e,
                w.locked,
                delta,
                caption.for_scene(&e.scene),
                #[cfg(feature = "audio")]
                app.muted,
            );
        }
        cpu_ms += now.elapsed().as_secs_f64() * 1000.;
        if c.benchmark {
            gl::sync();
            samples.push(now.elapsed().as_secs_f64() * 1000.);
        }
        let error = gl::check();
        if error != 0 {
            return Err(format!("OpenGL error 0x{error:04x}"));
        }
        frames += 1;
        window_frames += 1;
        if frames == c.frames {
            #[cfg(feature = "partition")]
            partition::report(&e);
            #[cfg(feature = "texture_stream")]
            texture_stream::report(&e);
            #[cfg(feature = "virtual_geometry")]
            {
                let s = e.renderer.visibility.virtual_geometry.stats();
                if s.models > 0 {
                    println!("Virtual models {}, instances {}, source {} tris, drawn {} tris, {} pages, {} calls, {} tested, {} culled, {} limited",s.models,s.instances,s.source_triangles,s.drawn_triangles,s.drawn_pages,s.draw_calls,s.tested,s.culled,s.limited);
                    println!("Cache {} pages, {} bytes, {} bytes read, {} evictions, {} faults, {} fallbacks, {} requests",s.resident,s.gpu_bytes,s.total_read,s.total_evictions,s.faults,s.fallbacks,s.requested);
                }
            }
            #[cfg(feature = "upscale")]
            println!(
                "Internal {} × {} / display {} × {} at {}%",
                e.renderer.size[0],
                e.renderer.size[1],
                e.renderer.display[0],
                e.renderer.display[1],
                e.renderer.scale()
            );
            #[cfg(feature = "radiance")]
            {
                let s = &e.renderer.radiance.stats;
                println!(
                    "Radiance probes {}, occupied voxels {}, updates {}, bytes {}",
                    s.active, s.occupied, s.updates, s.bytes
                );
            }
            #[cfg(feature = "surface_cache")]
            {
                let c = e.surface_cache_stats();
                println!(
                    "Surface cards {}, updates {}, screen probes {}×{}",
                    c.cards, c.updates, c.probe_size[0], c.probe_size[1]
                );
            }
            #[cfg(feature = "radiosity")]
            if c.radiosity != 0 {
                let r = e.radiosity_stats();
                println!(
                    "Radiosity {}/{} bounces, {} passes, {} bytes",
                    r.visible, r.bounces, r.passes, r.bytes
                );
            }
            #[cfg(feature = "shadow_pages")]
            {
                let s = &e.renderer.pages.stats;
                println!(
                    "Shadow pages requested {}, hits {}, resident {}, drawn {}, evicted {}",
                    s.requested, s.hits, s.resident, s.drawn, s.evicted
                );
            }
            #[cfg(feature = "occlusion")]
            {
                let s = e.renderer.visibility.occlusion_stats();
                println!("Occlusion {} x {}, covered {}, occluders {}, tested {}, hidden {}, clusters {}, hidden clusters {}",s.raster.width,s.raster.height,s.raster.covered,s.raster.occluders,s.tested,s.hidden,s.cluster_tests,s.hidden_clusters);
            }
            if let Some(path) = &c.capture {
                save(path).map_err(|e| e.to_string())?;
            }
            break;
        }
        if let Some(w) = &window {
            #[cfg(windows)]
            w.swap()?;
            #[cfg(not(windows))]
            w.swap();
            if title_time.elapsed() >= Duration::from_millis(450) {
                let fps = window_frames as f64 / title_time.elapsed().as_secs_f64();
                w.title(&title(&e, w, fps, caption));
                window_frames = 0;
                title_time = Instant::now();
            }
            let cap = Duration::from_micros(if e.paused { 33_333 } else { 6800 });
            if let Some(time) = cap.checked_sub(now.elapsed()) {
                std::thread::sleep(time);
            }
        }
    }
    gl::sync();
    let elapsed = started.elapsed().as_secs_f64();
    #[cfg(feature = "checkpoint")]
    if let Some(path) = &c.save_on_exit {
        let bytes = e.save_checkpoint(&extra)?;
        let mut file = std::fs::File::create_new(path).map_err(|why| format!("{path} {why}"))?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|why| why.to_string())?;
        println!("Wrote {} checkpoint bytes to {path}", bytes.len());
    }
    let s = e.renderer.stats;
    println!("{} x {} | {} frames in {:.3}s | {:.1} fps | {:.2} ms CPU submission | {} draws | {} visible triangles",
        s.width,s.height,frames,elapsed,frames as f64/elapsed,cpu_ms/frames.max(1) as f64,s.draws,s.main_triangles);
    if !samples.is_empty() {
        samples.sort_by(f64::total_cmp);
        let percentile = |p: usize| samples[(samples.len() - 1) * p / 100];
        println!(
            "Synchronized frame time: median {:.2} ms, p95 {:.2} ms, p99 {:.2} ms",
            percentile(50),
            percentile(95),
            percentile(99)
        );
    }
    Ok(())
}
fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_parser_follow_the_compiled_features() {
        let usage = help();
        assert!(usage.starts_with(&version()));
        assert!(usage.contains(std::env::consts::ARCH));
        assert!(usage.contains("--version"));
        for (args, enabled) in [
            ("--scene relay", cfg!(feature = "worlds")),
            ("--level test.scw", cfg!(feature = "levels")),
            ("--surface-cache test.bin", cfg!(feature = "surface_cache")),
            ("--radiosity 3", cfg!(feature = "radiosity")),
            ("--model test.obj", cfg!(feature = "models")),
            ("--weather 1,0.5,0.45,0.2,0,-1", cfg!(feature = "weather")),
            (
                "--reflection-maps test.scre",
                cfg!(feature = "reflection_maps"),
            ),
            ("--partition test.scpart", cfg!(feature = "partition")),
            ("--fly", cfg!(feature = "gameplay")),
            ("--reduced-motion", cfg!(feature = "gameplay")),
            ("--mute", cfg!(feature = "audio")),
            ("--load-save game.scsave", cfg!(feature = "checkpoint")),
            ("--save-on-exit new.scsave", cfg!(feature = "checkpoint")),
        ] {
            let flag = args.split_whitespace().next().unwrap();
            assert_eq!(usage.contains(flag), enabled, "{flag} help");
            let result = parse(args.split_whitespace().map(str::to_owned));
            assert_eq!(result.is_ok(), enabled, "{flag} parser");
        }
        assert_eq!(usage.contains("toggles sound"), cfg!(feature = "audio"));
        assert_eq!(usage.contains("switch worlds"), cfg!(feature = "worlds"));
        assert_eq!(usage.contains("HUD"), cfg!(feature = "gameplay"));
        assert_eq!(usage.contains("TAA"), cfg!(feature = "taa"));
    }

    #[test]
    fn benchmark_and_capture_need_only_the_renderer() {
        let args =
            "--headless --benchmark --frames 45 --quality 0 --size 640x360 --capture out.ppm";
        let c = parse(args.split_whitespace().map(str::to_owned)).unwrap();
        assert!(c.headless && c.benchmark);
        assert_eq!((c.frames, c.width, c.height, c.quality), (45, 640, 360, 0));
        assert_eq!(c.capture.as_deref(), Some("out.ppm"));
    }

    #[test]
    fn debug_views_skip_absent_render_passes() {
        let has = |id| VIEWS.iter().any(|&(i, _)| i == id);
        assert!(VIEWS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(has(0) && has(1) && has(2) && has(5) && has(7));
        assert_eq!(has(3), cfg!(feature = "indirect"));
        assert_eq!(has(4), cfg!(feature = "indirect"));
        assert_eq!(has(6), cfg!(feature = "shadows"));
    }

    #[cfg(feature = "worlds")]
    #[test]
    fn switching_away_from_a_bundle_discards_its_caption() {
        let mut scene = Scene::blank(schwartz::terrain::STAGE, 0);
        let bundle = Caption {
            title: "Test",
            objective: "Find the exit.",
        };
        assert_eq!(bundle.for_scene(&scene).objective, bundle.objective);
        scene.preset = Some(1);
        let selected = bundle.for_scene(&scene);
        assert_eq!(selected.title, "Red Canyon");
        assert!(selected.objective.is_empty());
    }
}
