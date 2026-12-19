//! Deterministic offscreen test for Schwartz's spatial and temporal resolve.
mod png;
mod quality;
#[allow(dead_code)]
#[path = "../../native/window.rs"]
mod window;
use schwartz::{
    engine::Engine,
    gpu::host as gl,
    level::Level,
    math::{v, TAU, V3},
    scene::Camera,
};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: usize = 1280;
const H: usize = 720;
const WHEEL: u32 = 48001;
const N: i32 = 32;
const WARM: i32 = 24;
const ROUNDS: usize = 3;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum PathKind {
    Fixed,
    Pan,
    Mover,
    Together,
    Cut,
    Reset,
}
use PathKind::*;
const PATHS: [PathKind; 6] = [Fixed, Pan, Mover, Together, Cut, Reset];

#[derive(Copy, Clone)]
struct Pose {
    camera: Camera,
    center: V3,
    angles: V3,
    jump: bool,
    reset: bool,
}
impl PathKind {
    fn name(self) -> &'static str {
        match self {
            Fixed => "fixed",
            Pan => "camera",
            Mover => "object",
            Together => "combined",
            Cut => "jump",
            Reset => "forced",
        }
    }
    fn pose(self, i: i32) -> Pose {
        let mut center = v(0., 2.83, -2.62);
        let mut angles = v(0., 15., 0.);
        let mut camera = Camera::new(v(-0.88, 1.79, 5.60), v(0., 2.17, -2.50), 54.);
        let mut jump = false;
        if matches!(self, Pan | Together) {
            let t = (i as f32 - 15.) * TAU / 104.;
            let s = t.sin();
            camera = Camera::new(
                v(
                    -0.88 + 1.52 * s,
                    1.79 + 0.24 * (t * 1.6).sin(),
                    5.3 + 0.3 * t.cos(),
                ),
                v(-0.48 * s, 2.17, -2.5),
                54.,
            );
        }
        if matches!(self, Mover | Together) {
            let t = (i as f32 - 15.) * TAU / 88.;
            center += v(1.38 * t.sin(), 0.19 * (2. * t).sin(), 0.56 + 0.19 * t.cos());
            angles = v(12. * (2. * t).sin(), 15. + 28. * t.sin(), i as f32 * 3.1);
        }
        if matches!(self, Cut | Reset) && i >= 0 {
            jump = i % 8 == 0;
            camera = match i / 8 {
                0 => Camera::new(v(4.29, 1.10, 1.25), v(0., 2.51, -2.5), 66.),
                1 => Camera::new(v(-4.75, 2.02, 0.28), v(0., 2.68, -2.5), 57.),
                2 => Camera::new(v(2.22, 3.8, 6.83), v(0., 1.4, -1.7), 54.),
                _ => camera,
            };
        }
        Pose {
            camera,
            center,
            angles,
            jump,
            reset: jump && self == Reset,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mode {
    scale: u32,
    temporal: bool,
    reference: bool,
}
impl Mode {
    const fn new(scale: u32, temporal: bool) -> Self {
        Self {
            scale,
            temporal,
            reference: false,
        }
    }
    fn label(self) -> String {
        if self.reference {
            "reference".to_owned()
        } else {
            format!(
                "{}{}",
                if self.temporal { "taa" } else { "spatial" },
                self.scale
            )
        }
    }
    fn output(self) -> (u32, u32) {
        let s = if self.reference { 2 } else { 1 };
        (s * W as u32, s * H as u32)
    }
}
const REFERENCE: Mode = Mode {
    scale: 100,
    temporal: false,
    reference: true,
};
const MODES: [Mode; 6] = [
    Mode::new(100, false),
    Mode::new(100, true),
    Mode::new(75, false),
    Mode::new(75, true),
    Mode::new(50, false),
    Mode::new(50, true),
];
struct Runner {
    e: Engine,
    wheel: usize,
    mode: Mode,
}
impl Runner {
    fn new(level: &Path) -> Result<Self> {
        let level = Level::decode(&fs::read(level)?)?;
        let wheel = level
            .scene
            .actors
            .iter()
            .position(|a| a.id == WHEEL)
            .ok_or("Expected Sundial and its moving wheel actor")?;
        let mut e = level.into_engine();
        e.options.quality = 2;
        Ok(Self {
            e,
            wheel,
            mode: MODES[0],
        })
    }
    fn begin(&mut self, mode: Mode, path: PathKind, warm: i32) {
        self.mode = mode;
        let (w, h) = mode.output();
        gl::resize(w as i32, h as i32);
        self.e.options.width = w;
        self.e.options.height = h;
        self.e.options.taa = mode.temporal;
        self.e.renderer.set_scale(mode.scale);
        // Keep the sun, sky, cloud noise and all simulation clocks fixed.
        self.e.rewind_effects();
        for i in -warm..0 {
            self.apply(path.pose(i));
            self.e.draw();
        }
        gl::sync();
        self.check();
    }
    fn apply(&mut self, pose: Pose) {
        self.e.scene.camera = pose.camera;
        let wheel = &mut self.e.scene.actors[self.wheel];
        wheel.pos = pose.center;
        wheel.rot = pose.angles;
        if pose.reset {
            self.e.renderer.reset = true;
        }
    }
    fn check(&self) {
        assert_eq!(gl::check(), 0, "OpenGL error");
        let s = self.e.renderer.stats;
        let (w, h) = self.mode.output();
        assert_eq!(self.e.renderer.display, [w, h]);
        assert_eq!(
            (s.width, s.height),
            (w * self.mode.scale / 100, h * self.mode.scale / 100)
        );
        assert!(s.main_triangles > 0 && s.passes > 0);
    }
}
fn poses(out: &Path) -> Result<()> {
    let mut f = BufWriter::new(fs::File::create(out.join("poses.csv"))?);
    writeln!(f,"path,frame,eye_x,eye_y,eye_z,yaw_rad,pitch_rad,fov_deg,object_x,object_y,object_z,rotate_x_deg,rotate_y_deg,rotate_z_deg,jump,forced_reset")?;
    for path in PATHS {
        for i in -WARM..N {
            let p = path.pose(i);
            write!(f, "{},{}", path.name(), i)?;
            for v in p
                .camera
                .encode()
                .into_iter()
                .chain(p.center.array())
                .chain(p.angles.array())
            {
                write!(f, ",{v}")?;
            }
            writeln!(f, ",{},{}", p.jump as u8, p.reset as u8)?;
        }
    }
    f.flush()?;
    Ok(())
}
fn timed(r: &mut Runner, out: &Path) -> Result<()> {
    let mut f = BufWriter::new(fs::File::create(out.join("frames.csv"))?);
    writeln!(f,"round,order,path,mode,frame,scale,temporal,width,height,jump,submit_ns,wall_ns,draws,passes,main_triangles,triangles,shadow_updates,tracked,moving,rejected,history,detected_cut")?;
    for round in 0..ROUNDS {
        for (k, path) in PATHS[..5].iter().copied().enumerate() {
            let mut cases = MODES;
            // Shift the first scale and reverse paired order to mitigate drift.
            cases.rotate_left((2 * (round + k)) % MODES.len());
            if (round + k) % 2 == 1 {
                cases.reverse();
            }
            for (order, mode) in cases.into_iter().enumerate() {
                r.begin(mode, path, WARM);
                let mut data = Vec::with_capacity(N as usize);
                for i in 0..N {
                    let p = path.pose(i);
                    r.apply(p);
                    let start = Instant::now();
                    r.e.draw();
                    let submit = start.elapsed().as_nanos();
                    gl::sync();
                    let wall = start.elapsed().as_nanos();
                    r.check();
                    data.push((
                        i,
                        p.jump,
                        submit,
                        wall,
                        r.e.renderer.stats,
                        r.e.renderer.pages.stats.drawn,
                        r.e.renderer.motion.stats,
                    ));
                }
                let mut wall: Vec<_> = data.iter().map(|d| d.3).collect();
                wall.sort_unstable();
                println!(
                    "Round {} {} {} p50 {:.3} ms",
                    round + 1,
                    path.name(),
                    mode.label(),
                    wall[wall.len() / 2] as f64 / 1e6
                );
                for (i, jump, submit, wall, s, updates, m) in data {
                    writeln!(
                        f,
                        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                        round + 1,
                        order + 1,
                        path.name(),
                        mode.label(),
                        i,
                        mode.scale,
                        mode.temporal as u8,
                        s.width,
                        s.height,
                        jump as u8,
                        submit,
                        wall,
                        s.draws,
                        s.passes,
                        s.main_triangles,
                        s.triangles,
                        updates,
                        m.tracked,
                        m.moving,
                        m.rejected,
                        m.history as u8,
                        m.cut as u8
                    )?;
                }
                f.flush()?;
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err(
            "Usage: temporal-study Sundial.scw NEW_RESULTS_DIR smoke|quick75|references|quality|timing|all"
                .into(),
        );
    }
    let out = Path::new(&args[1]);
    let workload = args[2].to_str().unwrap_or_default();
    if !matches!(
        workload,
        "smoke" | "quick75" | "references" | "quality" | "timing" | "all"
    ) {
        return Err("Unknown workload".into());
    }
    fs::create_dir(out)?;
    poses(out)?;
    let _egl = window::Headless::new((2 * W) as i32, (2 * H) as i32)?;
    gl::init(W as i32, H as i32);
    let mut r = Runner::new(Path::new(&args[0]))?;
    println!("Modules  {}\nOutput  {W}x{H}   Quality  {}   Frames per clip  {N}   Warmup  {WARM}   Timing rounds  {ROUNDS}",schwartz::MODULES,r.e.options.quality);
    if matches!(workload, "timing" | "all") {
        timed(&mut r, out)?;
    }
    if workload != "timing" {
        quality::study(&mut r, out, workload)?;
    }
    Ok(())
}
