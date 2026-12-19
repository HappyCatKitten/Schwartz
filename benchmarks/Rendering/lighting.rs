//! Controlled perturbations of the off-camera source in radiance_gallery.scw.
use super::*;
use images::{Images, Shot, CHROME, FULL, MATTE};
use schwartz::{
    math::{v, V3},
    scene::{field, kind, Actor, Scene},
};
const SOURCE: u32 = 47001;
const REGIONS: [images::Region; 3] = [FULL, MATTE, CHROME];
const SETTLE: usize = 8;
#[derive(Clone, Copy)]
pub struct Panel {
    name: &'static str,
    pub x: f32,
    color: V3,
    glow: f32,
}
pub const WARM: Panel = Panel {
    name: "warm",
    x: -1.85,
    color: v(1., 0.39, 0.11),
    glow: 2.45,
};
pub const RIGHT: Panel = Panel {
    name: "right",
    x: 1.75,
    ..WARM
};
const COOL: Panel = Panel {
    name: "cool",
    color: v(0.04, 0.72, 1.),
    glow: 4.25,
    ..RIGHT
};
const BLACK: Panel = Panel {
    name: "unlit",
    glow: 0.,
    ..WARM
};
const STATES: [Panel; 4] = [WARM, RIGHT, COOL, BLACK];

impl Panel {
    fn apply(self, e: &mut Engine, slot: usize) {
        let actor = &mut e.scene.actors[slot];
        actor.pos.x = self.x;
        actor.mat.color = self.color;
        actor.mat.glow = self.glow;
        check_hidden(&e.scene.camera, actor);
    }
}
/// The closest corner of an axis-aligned panel must be behind the eye.
pub fn check_hidden(cam: &Camera, panel: &Actor) {
    let back = cam.axes()[2];
    let margin = (panel.pos - cam.pos).dot(back) - 0.5 * panel.size.dot(back.abs());
    assert!(
        margin > 0.,
        "An emitter corner entered the camera half-space"
    );
}
pub fn find_panel(scene: &Scene) -> Result<usize> {
    let slot = scene
        .actors
        .iter()
        .position(|a| a.id == SOURCE)
        .ok_or("Missing gallery source 47001")?;
    let a = &scene.actors[slot];
    if a.kind != kind::BOX
        || a.rot.len2() != 0.
        || a.range > 0.051
        || a.amplitude != 0.
        || (a.pos.x - WARM.x).abs() > 1e-4
        || (a.mat.color - WARM.color).len() > 1e-4
        || (a.mat.glow - WARM.glow).abs() > 1e-4
    {
        return Err("Supply gallery.scw from the unmodified radiance_gallery example".into());
    }
    check_hidden(&scene.camera, a);
    Ok(slot)
}

/// Mean final RGB over each patch and a separate CPU probe query at a
/// point on each sphere facing the camera. The two sets have different units.
fn record(
    out: &mut BufWriter<File>,
    e: &Engine,
    shot: &Shot,
    name: &str,
    frame: usize,
) -> Result<()> {
    let s = e.renderer.radiance.stats;
    for (region, x) in [(MATTE, -2.23), (CHROME, 0.)] {
        let ball = e
            .scene
            .actors
            .iter()
            .find(|a| a.kind == kind::SPHERE && (a.pos.x - x).abs() < 0.001)
            .ok_or("Missing gallery sphere")?;
        let n = (e.scene.camera.pos - ball.pos).norm();
        let sample = e
            .renderer
            .radiance
            .sample(ball.pos + n * (ball.size.x * 0.5), n);
        let ([r, g, b], cx) = shot.mean(region);
        writeln!(out,"{name},{frame},{},{r:.4},{g:.4},{b:.4},{cx:.4},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{}",
            region.name,sample.bounce.x,sample.bounce.y,sample.bounce.z,sample.sky,sample.confidence,
            s.active,s.occupied,u8::from(s.updated),s.pending,s.rays,s.updates)?;
    }
    Ok(())
}

pub fn gallery(study: &Study, slot: usize, engine: &mut Engine, images: &mut Images) -> Result<()> {
    let mut out = BufWriter::new(File::create(study.out.join("patches.csv"))?);
    writeln!(out,"sample,frame,region,r,g,b,red_center_x,bounce_r,bounce_g,bounce_b,sky,confidence,active,occupied,updated,pending,rays,updates")?;
    for room in ["lit", "dark"] {
        if room == "dark" {
            for id in [field::SUN_POWER, field::AMBIENT, field::BLOOM] {
                engine.scene.settings[id] = 0.;
            }
            for a in &mut engine.scene.actors {
                a.mat.glow = 0.;
            }
        }
        let mut baselines = Vec::<(String, Shot)>::new();
        for profile in PROFILES {
            let mut cases = Vec::<(String, Shot)>::new();
            for (index, state) in STATES.iter().enumerate() {
                profile.reset(engine, false);
                state.apply(engine, slot);
                for _ in 0..SETTLE {
                    engine.draw();
                }
                let s = engine.renderer.radiance.stats;
                assert!(!s.updated && s.pending == 0);
                assert_eq!(s.active > 0, profile == Profile::On);
                let shot = Shot::read();
                let name = format!("{room}-{}-{}", profile.name(), state.name);
                record(&mut out, engine, &shot, &name, SETTLE)?;
                Images::capture(study, &name, &shot)?;
                if profile == Profile::On {
                    let control = &baselines[index];
                    images.compare(&REGIONS, (&control.0, &control.1), (&name, &shot))?;
                }
                if let Some((ref_name, reference)) = cases.first() {
                    images.compare(&REGIONS, (ref_name, reference), (&name, &shot))?;
                }
                cases.push((name, shot));
            }
            // Screen-space noise changes with the frame index even with TAA
            // off. Match each step to a settled cool run at the same index.
            profile.reset(engine, false);
            COOL.apply(engine, slot);
            let mut reference = Vec::with_capacity(SETTLE);
            for index in 0..2 * SETTLE {
                engine.draw();
                if index >= SETTLE {
                    reference.push(Shot::read());
                }
            }
            // Step directly from warm left to cool right without discarding the field.
            profile.reset(engine, false);
            WARM.apply(engine, slot);
            for _ in 0..SETTLE {
                engine.draw();
            }
            COOL.apply(engine, slot);
            let name = format!("{room}-{}-step", profile.name());
            for frame in 1..=SETTLE {
                engine.draw();
                let shot = Shot::read();
                record(&mut out, engine, &shot, &name, frame)?;
                images.compare(
                    &REGIONS,
                    (
                        &format!("{room}-{}-settled-{frame}", profile.name()),
                        &reference[frame - 1],
                    ),
                    (&format!("{name}-{frame}"), &shot),
                )?;
            }
            if profile == Profile::Off {
                baselines = cases;
            }
        }
    }
    Ok(out.flush()?)
}
pub const SCENE: &str = if cfg!(feature = "relay") {
    "relay"
} else {
    "gallery"
};
pub const COLUMNS: &str = "active,occupied,updated,pending,rays,rasterized,upload_bytes";
pub const PARAM: &str = "panel_x";
type Stats = schwartz::radiance::Stats;
pub fn stats(e: &Engine) -> Stats {
    e.renderer.radiance.stats
}
pub fn format_stats(old: &Stats, new: &Stats) -> String {
    let bytes = if new.updated { new.bytes } else { 0 };
    format!(
        "{},{},{},{},{},{},{bytes}",
        new.active,
        new.occupied,
        u8::from(new.updated),
        new.pending,
        new.rays,
        new.rasterizations - old.rasterizations
    )
}
pub fn enable(e: &mut Engine, p: Profile) {
    e.renderer.radiance.enabled = p == Profile::On
}
pub fn init(level: Option<Level>) -> Result<(Engine, Option<usize>)> {
    match level {
        Some(level) => {
            let index = find_panel(&level.scene)?;
            Ok((level.into_engine(), Some(index)))
        }
        None => Ok((Engine::new(schwartz::scene::Scene::new(0)), None)),
    }
}
pub fn drive(e: &mut Engine, source: Option<usize>, x: f32) {
    if let Some(slot) = source {
        let actor = &mut e.scene.actors[slot];
        actor.pos.x = x;
        check_hidden(&e.scene.camera, actor);
    }
}
fn phase(i: usize) -> f32 {
    (i % FRAMES) as f32 / FRAMES as f32
}
fn fixed(camera: Camera, _: usize) -> Pose {
    Pose {
        camera,
        time: 0.,
        param: WARM.x,
    }
}
fn slide(camera: Camera, n: usize) -> Pose {
    let shift = 0.5 - 0.5 * (schwartz::math::TAU * phase(n)).cos();
    Pose {
        camera,
        time: 0.,
        param: WARM.x + (RIGHT.x - WARM.x) * shift,
    }
}
fn orbit(home: Camera, n: usize) -> Pose {
    let camera = schwartz::engine::benchmark_pose(home, phase(n));
    Pose {
        camera,
        time: (n + 1) as f32 / 60.,
        param: 0.,
    }
}
pub const ORBIT: Workload = Workload {
    name: "orbit",
    warmup: FRAMES,
    pose: orbit,
};
pub fn workloads() -> &'static [Workload] {
    if cfg!(feature = "relay") {
        &[ORBIT]
    } else {
        &[
            Workload {
                name: "fixed",
                warmup: 48,
                pose: fixed,
            },
            Workload {
                name: "slide",
                warmup: FRAMES,
                pose: slide,
            },
        ]
    }
}
pub fn quality(study: &Study, e: &mut Engine, images: &mut Images) -> Result<()> {
    if let Some(slot) = study.source {
        gallery(study, slot, e, images)
    } else {
        images.orbit(study, e)
    }
}
