//! Matched offscreen renderer experiments. One engine and EGL context per scene.
//! run.py builds separate feature sets so the gallery never links showcase content.
#[cfg(feature = "court")]
#[path = "court.rs"]
mod experiment;
#[cfg(not(feature = "court"))]
#[path = "lighting.rs"]
mod experiment;
mod images;
#[allow(dead_code)]
#[path = "../../native/window.rs"]
mod window;

use schwartz::{engine::Engine, gpu::host as gl, level::Level, scene::Camera};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: usize = 1280;
const H: usize = 720;
const FRAMES: usize = 180;
const ROUNDS: usize = 3;

/// A mode supplies one or more deterministic sequences and instrument counters.
/// Profile ordering, timing, GL checks and frame output are shared across modes.
#[derive(Clone, Copy)]
struct Workload {
    name: &'static str,
    warmup: usize,
    pose: fn(Camera, usize) -> Pose,
}
impl Workload {
    fn poses(&self, home: Camera) -> Vec<Pose> {
        (0..self.warmup + FRAMES)
            .map(|i| (self.pose)(home, i))
            .collect()
    }
}
struct Pose {
    camera: Camera,
    time: f32,
    param: f32,
}
impl Pose {
    fn apply(&self, engine: &mut Engine, source: Option<usize>) {
        engine.scene.camera = self.camera;
        engine.time = self.time;
        experiment::drive(engine, source, self.param);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Off,
    On,
}
const PROFILES: [Profile; 2] = [Profile::Off, Profile::On];
impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
        }
    }
    fn reset(self, e: &mut Engine, taa: bool) {
        experiment::enable(e, self);
        e.options.taa = taa;
        e.rewind_effects();
    }
}

struct Study<'a> {
    out: &'a Path,
    source: Option<usize>,
    home: Camera,
    captures: bool,
}
impl Study<'_> {
    fn scene(&self) -> &'static str {
        experiment::SCENE
    }
    fn timing(&self, engine: &mut Engine) -> Result<()> {
        let mut out = BufWriter::new(File::create(self.out.join("frames.csv"))?);
        writeln!(out,"scene,path,round,order,profile,frame,wall_ns,submit_ns,draws,triangles,main_triangles,passes,width,height,{},camera_x,camera_y,camera_z,yaw,pitch,time,{}",experiment::COLUMNS,experiment::PARAM)?;
        let workloads = experiment::workloads();
        for &path in workloads {
            let poses = path.poses(self.home);
            let (warm, measured) = poses.split_at(path.warmup);
            for round in 0..ROUNDS {
                let mut profiles = PROFILES;
                if round % 2 == 1 {
                    profiles.reverse();
                }
                for (order, profile) in profiles.into_iter().enumerate() {
                    profile.reset(engine, true);
                    for pose in warm {
                        pose.apply(engine, self.source);
                        engine.draw();
                        gl::sync();
                    }
                    assert_eq!(gl::check(), 0);
                    let mut data = Vec::with_capacity(FRAMES);
                    for pose in measured {
                        pose.apply(engine, self.source);
                        let old = experiment::stats(engine);
                        let start = Instant::now();
                        engine.draw();
                        let submission = start.elapsed().as_nanos();
                        gl::sync();
                        let wall = start.elapsed().as_nanos();
                        assert_eq!(gl::check(), 0);
                        let s = engine.renderer.stats;
                        data.push((wall, submission, s, old, experiment::stats(engine)));
                    }
                    for (i, ((wall, submission, s, old, new), p)) in
                        data.iter().zip(measured).enumerate()
                    {
                        let c = p.camera;
                        let stats = experiment::format_stats(old, new);
                        writeln!(out,"{},{},{},{},{},{i},{wall},{submission},{},{},{},{},{},{},{stats},{},{},{},{},{},{},{}",
                            self.scene(),path.name,round+1,order+1,profile.name(),
                            s.draws,s.triangles,s.main_triangles,s.passes,s.width,s.height,
                            c.pos.x,c.pos.y,c.pos.z,c.yaw,c.pitch,p.time,p.param)?;
                    }
                    out.flush()?;
                    let mut wall: Vec<_> = data.iter().map(|d| d.0).collect();
                    wall.sort_unstable();
                    let median = (wall[FRAMES / 2 - 1] + wall[FRAMES / 2]) as f64 / 2e6;
                    println!(
                        "{} {} round {} {} median {median:.4} ms",
                        self.scene(),
                        path.name,
                        round + 1,
                        profile.name()
                    );
                }
            }
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let output = args.next().ok_or("Usage: rendering-study NEW_DIRECTORY [--gallery gallery.scw | --court court.scw] [--captures] [--quality-only | --timing-only]")?;
    let out = Path::new(&output);
    let mut level_path = None;
    let (mut timing, mut quality, mut captures) = (true, true, false);
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some(opt) if opt == format!("--{}", experiment::SCENE) && opt != "--relay" => {
                level_path = Some(args.next().ok_or("Expected a level file")?)
            }
            Some("--timing-only") => quality = false,
            Some("--quality-only") => timing = false,
            Some("--captures") => captures = true,
            _ => return Err(format!("Unknown option {}", flag.to_string_lossy()).into()),
        }
    }
    if (!timing && !quality) || (captures && !quality) {
        return Err("Choose timing only, quality only or both. Captures require quality.".into());
    }
    if (experiment::SCENE == "relay") == level_path.is_some() {
        return Err(format!(
            "Expected {} workload with corresponding level argument",
            experiment::SCENE
        )
        .into());
    }
    let level = level_path
        .map(fs::read)
        .transpose()?
        .map(|bytes| Level::decode(&bytes))
        .transpose()?;
    fs::create_dir(out)?;
    let _display = window::Headless::new(W as i32, H as i32)?;
    gl::init(W as i32, H as i32);
    let (mut engine, source) = experiment::init(level)?;
    engine.options.width = W as u32;
    engine.options.height = H as u32;
    engine.options.quality = 2;
    let study = Study {
        out,
        home: engine.scene.camera,
        source,
        captures,
    };
    let mut info = File::create(out.join("inputs.txt"))?;
    writeln!(
        info,
        "Scene {}\nModules {}\nResolution {W} × {H}\nQuality {}\nActors {}\nHome camera {:?}",
        study.scene(),
        schwartz::MODULES,
        engine.options.quality,
        engine.scene.actors.len(),
        study.home.encode()
    )?;
    if timing {
        study.timing(&mut engine)?;
    }
    if quality {
        let mut images = images::Images::new(&study)?;
        experiment::quality(&study, &mut engine, &mut images)?;
        images.finish()?;
    }
    Ok(())
}
