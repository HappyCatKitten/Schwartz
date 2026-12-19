//! Native replay of the Nightshift Pursuit camera along the centre lane.
//! run.py stages this file with the tested engine's window host and links
//! the rlib produced by that checkout. No input events or wall-clock motion.
mod png;
#[allow(dead_code)]
mod window;

use schwartz::{
    engine::Engine,
    gpu::host as gl,
    level::Level,
    math::{v, V3},
    scene::{kind, Camera, Scene},
};
use std::f64::consts::TAU;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: usize = 1440;
const H: usize = 900;
const WARM: usize = 36;
const MEASURE: usize = 180;
const CHECKS: [usize; 3] = [1, MEASURE / 2, MEASURE];
const R: f64 = 65.;
const SPEED: f64 = 72. / 3.6;
const HZ: f64 = 60.;
const TYRE: f64 = 0.344;

struct Rig {
    initial: [V3; 11],
    trains: Vec<(usize, f64)>,
    rear_lamp_reversed: bool,
    chase: Camera,
    #[cfg(current)]
    anchor: V3,
}

impl Rig {
    fn new(level: &Level) -> Self {
        let actors = &level.scene.actors;
        let initial = std::array::from_fn(|i| {
            let a = &actors[i];
            if i < 7 {
                assert_eq!(a.id, 49001 + i as u32);
                assert!(a.kind >= kind::CUSTOM);
            } else {
                assert_eq!(a.id, 49101 + (i - 7) as u32);
                assert_eq!(a.kind, kind::POINT);
                assert!(a.mat.glow > 0.);
                #[cfg(current)]
                assert_ne!(a.flags & schwartz::scene::PRIORITY_LIGHT, 0);
            }
            a.pos
        });
        let trains: Vec<_> = actors
            .iter()
            .enumerate()
            .filter(|(_, a)| (49201..=49248).contains(&a.id))
            .map(|(i, a)| (i, f64::from(a.rot.y).to_radians()))
            .collect();
        assert!(!trains.is_empty(), "Expected the Nightshift monorail");
        let chase = Camera::new(v(0., 2.48, 7.48), v(-0.89, 0.43, -3.85), 52.);
        #[cfg(current)]
        let anchor = level.meshes[(actors[0].kind - kind::CUSTOM) as usize]
            .bounds()
            .0;
        Self {
            initial,
            trains,
            rear_lamp_reversed: actors[10].rot.y != 0.,
            chase,
            #[cfg(current)]
            anchor,
        }
    }

    /// The browser advances the car before drawing each frame. Keep the
    /// angular phase unrounded until writing each single-precision actor.
    fn apply(&self, scene: &mut Scene, step: usize) {
        let t = step as f64 / HZ;
        let distance = t * SPEED;
        let angle = (distance / R) % TAU;
        let (s, c) = angle.sin_cos();
        let arc = |p: V3| {
            let r = R + f64::from(p.x);
            let z = f64::from(p.z);
            v((r * c + z * s - R) as f32, p.y, (-r * s + z * c) as f32)
        };
        for (i, p) in self.initial.iter().copied().enumerate() {
            let a = &mut scene.actors[i];
            a.pos = arc(p);
            let mut yaw = angle;
            if i == 10 && self.rear_lamp_reversed {
                yaw += TAU * 0.5;
            }
            if (3..7).contains(&i) {
                let x = f64::from(p.x);
                a.rot.x = ((-distance / TYRE * (1. + x / R)).to_degrees() % 360.) as f32;
                if i < 5 {
                    yaw += 2.704_f64.atan2(R + x);
                }
            }
            a.rot.y = yaw.to_degrees() as f32;
        }
        for &(i, start) in &self.trains {
            let yaw = (start - 0.217 * t) % TAU;
            let a = &mut scene.actors[i];
            a.pos.x = (71.622 * yaw.cos() - R) as f32;
            a.pos.z = (-71.622 * yaw.sin()) as f32;
            a.rot.y = yaw.to_degrees() as f32;
        }
        scene.camera = Camera {
            pos: arc(self.chase.pos),
            yaw: self.chase.yaw - angle as f32,
            ..self.chase
        };
    }

    /// Run without a GPU. Check the physical trajectory and save the exact
    /// path, including every warm-up frame and the authored starting pose.
    fn trace(&self, scene: &mut Scene, path: &Path) -> Result<()> {
        let mut f = BufWriter::new(fs::File::create(path)?);
        writeln!(f,"step,distance_m,eye_x,eye_y,eye_z,yaw,pitch,fov,body_x,body_y,body_z,front_left_spin,front_right_spin,rear_left_spin,rear_right_spin,lamp_x,lamp_y,lamp_z,rail_x,rail_y,rail_z")?;
        for step in 0..=WARM + MEASURE {
            self.apply(scene, step);
            let a = &scene.actors;
            let origin = a[0].pos;
            let distance = step as f64 * SPEED / HZ;
            assert!(((origin.x + R as f32).hypot(origin.z) - R as f32).abs() < 2.0e-5);
            for (i, p) in self.initial.iter().enumerate() {
                let expected = (*p - self.initial[0]).len();
                assert!(((a[i].pos - origin).len() - expected).abs() < 2.0e-5);
            }
            if step > 0 {
                assert_ne!(a[3].rot.x, a[4].rot.x);
                assert_ne!(a[5].rot.x, a[6].rot.x);
            }
            write!(f, "{step},{distance:.6}")?;
            for n in scene
                .camera
                .encode()
                .into_iter()
                .chain(origin.array())
                .chain(a[3..7].iter().map(|wheel| wheel.rot.x))
                .chain(a[8].pos.array())
                .chain(a[self.trains[0].0].pos.array())
            {
                write!(f, ",{n}")?;
            }
            writeln!(f)?;
        }
        f.flush()?;
        Ok(())
    }
}

#[derive(Default)]
struct Probe {
    side: u32,
    faces: u32,
    triangles: u32,
    error: f32,
}

#[cfg(current)]
fn check_probe(e: &Engine, rig: &Rig, step: usize, mode: &str) -> Probe {
    use schwartz::math::{Quat, M4};
    let p = e.renderer.probe.stats();
    if mode == "probe-off" {
        assert!(!p.active && p.faces == 0);
        return Probe::default();
    }
    let body = &e.scene.actors[0];
    let actual = M4::trs(body.pos, Quat::euler(body.rot), body.size).transform(rig.anchor);
    let error = (p.origin - actual).len();
    assert!(
        p.active && p.side > 0 && error < 0.001,
        "Probe lost the shell at step {step}"
    );
    if step == 1 {
        assert_eq!(p.faces, 6, "Initial probe capture");
    } else {
        assert!(
            p.faces <= 2,
            "Probe exceeded the warm face budget at step {step}"
        );
    }
    Probe {
        side: p.side,
        faces: p.faces,
        triangles: p.triangles,
        error,
    }
}

#[cfg(not(current))]
fn check_probe(_: &Engine, _: &Rig, _: usize, _: &str) -> Probe {
    Probe::default()
}

fn validate(e: &Engine, scale: u32) {
    assert_eq!(gl::check(), 0, "OpenGL error");
    let r = &e.renderer;
    let s = r.stats;
    let m = r.motion.stats;
    assert_eq!(r.display, [W as u32, H as u32]);
    assert_eq!(
        (s.width, s.height),
        if scale == 100 {
            (1440, 900)
        } else {
            (1080, 676)
        }
    );
    assert!(s.main_triangles > 0 && s.passes > 0);
    assert!(
        m.history && !m.cut && m.moving >= 7,
        "History lost during steady pursuit"
    );
    // Instances of the same actor in the reflection and probe lists do
    // not carry main-view motion IDs. Require a valid record for every
    // car component in the primary pass, including the four rolling tyres.
    let mut parts = 0u32;
    for instance in &r.visibility.instances {
        let record = instance.color_id[3] as u32;
        let id = record & 65535;
        if (49001..=49007).contains(&id) && (3..=194).contains(&(record >> 16)) {
            parts |= 1 << (id - 49001);
        }
    }
    assert_eq!(parts, 127, "Missing a primary car motion record");
}

// Read the integer actor ID + temporal code from the existing geometry
// framebuffer. This extra readback is used exclusively in untimed replays.
#[link(name = "GL")]
extern "C" {
    fn glReadBuffer(src: u32);
}

fn identity() -> (usize, usize, Vec<u8>) {
    let _ = gl::read_target(6);
    // SAFETY: target 6 is the bound G-buffer, with colour attachments
    // 0..2. Restore the initial read buffer immediately after this read.
    unsafe { glReadBuffer(0x8ce2) };
    let (w, h, bytes) = gl::read_target(6);
    unsafe { glReadBuffer(0x8ce0) };
    assert_eq!(gl::check(), 0, "Identity attachment read failed");
    (w as usize, h as usize, bytes)
}

fn capture(path: &Path, frame: usize, save: bool) -> Result<()> {
    let (w, h, bytes) = gl::readback();
    assert_eq!((w, h), (W as i32, H as i32));
    let mut image: Vec<[u8; 4]> = bytes
        .chunks_exact(4)
        .map(|p| p.try_into().unwrap())
        .collect();
    let (iw, ih, ids) = identity();
    let mut count = [0usize; 7];
    for pixel in ids.chunks_exact(4) {
        let id = u16::from_le_bytes([pixel[0], pixel[1]]);
        if (49001..=49007).contains(&id) {
            assert!((3..=194).contains(&pixel[3]), "Car pixel missing motion");
            count[(id - 49001) as usize] += 1;
        }
    }
    assert!(
        count[0] > iw * ih / 500 && count[2] > 100,
        "Expected shell and luminous trim"
    );
    let highlights = image
        .iter()
        .filter(|p| p[0].max(p[1]).max(p[2]) > 200)
        .count();
    let shadows = image
        .iter()
        .filter(|p| p[0].max(p[1]).max(p[2]) < 70)
        .count();
    assert!(
        highlights > 1000 && shadows > 1000,
        "Degenerate colour range"
    );
    let checksum = png::checksum(&bytes);
    println!(
        "Capture {frame},{checksum:08x},{highlights},{shadows},{}",
        count.map(|n| n.to_string()).join(",")
    );
    if save {
        png::save(&path.join("pursuit.png"), &image, [0, 0, W, H])?;
    }
    // Raw comparison only. Reuse alpha for the nearest internal identity
    // mask at the centre of each display pixel. PNGs preserve display RGB.
    for (i, p) in image.iter_mut().enumerate() {
        let x = (2 * (i % W) + 1) * iw / (2 * W);
        let y = (2 * (i / W) + 1) * ih / (2 * H);
        let off = (y * iw + x) * 4;
        let id = u16::from_le_bytes([ids[off], ids[off + 1]]);
        p[3] = u8::from((49001..=49007).contains(&id));
    }
    fs::write(path.join(format!("{frame}.raw")), image.as_flattened())?;
    Ok(())
}

fn compare(a: &Path, b: &Path) -> Result<()> {
    let lhs = fs::read(a)?;
    let rhs = fs::read(b)?;
    assert_eq!(lhs.len(), W * H * 4);
    assert_eq!(rhs.len(), lhs.len());
    let (mut changed, mut pixels, mut union, mut car_changed) = (0u64, 0u64, 0u64, 0u64);
    let (mut abs, mut car_abs, mut sq, mut peak) = (0u64, 0u64, 0u64, 0u64);
    for (p, q) in lhs.chunks_exact(4).zip(rhs.chunks_exact(4)) {
        let diff = p[..3] != q[..3];
        let car = p[3] > 0 && q[3] > 0;
        changed += u64::from(diff);
        union += u64::from(p[3] > 0 || q[3] > 0);
        pixels += u64::from(car);
        car_changed += u64::from(car && diff);
        for c in 0..3 {
            let d = u64::from(p[c].abs_diff(q[c]));
            abs += d;
            sq += d * d;
            peak = peak.max(d);
            if car {
                car_abs += d;
            }
        }
    }
    assert!(pixels > 0 && union >= pixels);
    let total = (W * H * 3) as f64;
    println!(
        "{changed},{peak},{:.6},{:.6},{pixels},{car_changed},{:.6},{:.6}",
        abs as f64 / total,
        (sq as f64 / total).sqrt(),
        car_abs as f64 / (pixels * 3) as f64,
        pixels as f64 / union as f64
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 3 && args[0] == "compare" {
        return compare(Path::new(&args[1]), Path::new(&args[2]));
    }
    if args.len() != 4 {
        return Err("Usage: drive LEVEL OUTPUT MODE SCALE".into());
    }
    let mut level = Level::decode(&fs::read(&args[0])?)?;
    let out = Path::new(&args[1]);
    let mode = args[2].to_str().unwrap_or_default();
    let scale: u32 = args[3].to_str().unwrap_or_default().parse()?;
    assert!(matches!(scale, 75 | 100));
    let rig = Rig::new(&level);
    println!("Modules {}", schwartz::MODULES);
    println!("Railcars {}", rig.trains.len());
    if mode == "trace" {
        return rig.trace(&mut level.scene, out);
    }
    assert!(matches!(
        mode,
        "time" | "images" | "repeat" | "contacts-off" | "probe-off" | "lamps-off"
    ));
    let _egl = window::Headless::new(W as i32, H as i32)?;
    gl::init(W as i32, H as i32);
    let mut e = level.into_engine();
    e.options.width = W as u32;
    e.options.height = H as u32;
    e.options.quality = 2;
    e.options.taa = true;
    e.renderer.set_scale(scale);
    #[cfg(current)]
    {
        e.renderer.weather.set(schwartz::weather::Conditions {
            rain: 0.82,
            wetness: 1.,
            clouds: 0.82,
            mist: 0.54,
            wind: [1.2, 0.35],
        });
        e.renderer.probe.enabled = mode != "probe-off";
        e.renderer.contacts_enabled = mode != "contacts-off";
    }
    if mode == "lamps-off" {
        for a in &mut e.scene.actors[7..11] {
            a.mat.glow = 0.;
        }
    }
    e.rewind_effects();
    let mut rows = Vec::with_capacity(MEASURE);
    for step in 1..=WARM + MEASURE {
        let start = Instant::now();
        rig.apply(&mut e.scene, step);
        e.tick((1. / HZ) as f32);
        let rig_ns = start.elapsed().as_nanos();
        e.draw();
        let submit_ns = start.elapsed().as_nanos();
        gl::sync();
        let wall_ns = start.elapsed().as_nanos();
        let probe = check_probe(&e, &rig, step, mode);
        if step <= WARM {
            continue;
        }
        validate(&e, scale);
        let frame = step - WARM;
        if mode == "time" {
            rows.push((
                frame,
                rig_ns,
                submit_ns,
                wall_ns,
                e.renderer.stats,
                e.renderer.motion.stats,
                probe,
            ));
        } else if CHECKS.contains(&frame) {
            capture(out, frame, mode == "images" && frame == MEASURE / 2)?;
        }
    }
    if mode == "time" {
        let mut f = BufWriter::new(fs::File::create(out)?);
        writeln!(f,"frame,rig_ns,submit_ns,wall_ns,width,height,draws,passes,visible,main_triangles,triangles,tracked,moving,rejected,history,cut,probe_side,probe_faces,probe_triangles,probe_error_m")?;
        for (i, rig, submit, wall, s, m, p) in rows {
            writeln!(
                f,
                "{i},{rig},{submit},{wall},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                s.width,
                s.height,
                s.draws,
                s.passes,
                s.visible,
                s.main_triangles,
                s.triangles,
                m.tracked,
                m.moving,
                m.rejected,
                m.history as u8,
                m.cut as u8,
                p.side,
                p.faces,
                p.triangles,
                p.error
            )?;
        }
        f.flush()?;
    }
    Ok(())
}
