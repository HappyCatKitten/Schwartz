//! Matched cascade and virtual-page tests for the generated Sun court.
use super::*;
use images::{Images, Shot, FULL};
use schwartz::{
    math::{v, ONE, TAU, V3},
    scene::{field, kind, sunlight, Actor, NO_SHADOW, SPIN},
    shadow_pages::Stats,
};

pub const SCENE: &str = "court";
pub const COLUMNS: &str = "requested,resident,hits,drawn,evicted,refreshed";
pub const PARAM: &str = "wheel_yaw_degrees";
pub fn stats(e: &Engine) -> Stats {
    e.renderer.pages.stats
}
pub fn format_stats(_: &Stats, s: &Stats) -> String {
    format!(
        "{},{},{},{},{},{}",
        s.requested, s.resident, s.hits, s.drawn, s.evicted, s.refreshed
    )
}
pub fn enable(e: &mut Engine, p: Profile) {
    e.renderer.pages_enabled = p == Profile::On
}
pub fn init(level: Option<Level>) -> Result<(Engine, Option<usize>)> {
    let level = level.ok_or("Missing sundial level")?;
    let wheel = level
        .scene
        .actors
        .iter()
        .position(|a| a.id == 48001 && a.action == SPIN)
        .ok_or("Missing Sun court mobile")?;
    check_canopy(&level)?;
    Ok((level.into_engine(), Some(wheel)))
}
pub fn drive(e: &mut Engine, source: Option<usize>, angle: f32) {
    let wheel = source.expect("Missing mobile actor");
    e.scene.actors[wheel].rot.y = angle;
}
fn fixed(camera: Camera, _: usize) -> Pose {
    Pose {
        camera,
        time: 0.,
        param: 15.,
    }
}
fn spin(camera: Camera, n: usize) -> Pose {
    Pose {
        camera,
        time: (n + 1) as f32 / 60.,
        param: 15. + (n % FRAMES) as f32 * 360. / FRAMES as f32,
    }
}
fn walk(home: Camera, n: usize) -> Pose {
    let t = (n % FRAMES) as f32 * TAU / FRAMES as f32;
    let eye = home.pos
        + v(
            2.75 * t.sin(),
            0.53 * (1. - t.cos()),
            -1.42 * (1. - t.cos()),
        );
    let look = v(0.65 * (2. * t).sin(), 1.7 + 0.47 * t.cos(), -2.5);
    spin(Camera::new(eye, look, home.fov), n)
}
pub fn workloads() -> &'static [Workload] {
    &[
        Workload {
            name: "court",
            warmup: 48,
            pose: fixed,
        },
        Workload {
            name: "spin",
            warmup: FRAMES,
            pose: spin,
        },
        Workload {
            name: "walk",
            warmup: FRAMES,
            pose: walk,
        },
    ]
}

// The analytical model uses the physical dimensions of the sundial slats.
// Fail if the asset changes, instead of testing against a stale reference.
const PITCH: f32 = 0.126;
const WIDTH: f32 = 0.036;
const HEIGHT: f32 = 0.048;
const LENGTH: f32 = 6.32;
const COUNT: usize = 63;
const CANOPY: u32 = kind::CUSTOM + 1;
fn check_canopy(level: &Level) -> Result<()> {
    let source = level
        .scene
        .actors
        .iter()
        .find(|a| a.kind == CANOPY)
        .ok_or("Missing canopy")?;
    if source.rot.len2() != 0. || source.size != ONE {
        return Err("Expected unscaled horizontal slats".into());
    }
    let mesh = &level.meshes[(CANOPY - kind::CUSTOM) as usize];
    let (boxes, rest) = mesh.verts.as_chunks::<24>();
    if !rest.is_empty() || boxes.len() != COUNT + 3 {
        return Err("Unexpected slat mesh layout".into());
    }
    for (i, corners) in boxes.iter().enumerate() {
        let (center, size) = if i < COUNT {
            (
                v((i as f32 - 31.) * PITCH, 0., 0.),
                v(WIDTH, HEIGHT, LENGTH),
            )
        } else {
            (v(0., -0.09, (i as f32 - 64.) * 3.06), v(8.06, 0.12, 0.083))
        };
        for vertex in corners {
            let error = ((vertex.p - center).abs() - size * 0.5)
                .abs()
                .max_component();
            if error > 1e-4 {
                return Err("The physical slat or brace dimensions changed".into());
            }
        }
    }
    Ok(())
}
// The ID attachment tells us exactly which surface occupies a pixel. The
// compositor's sun visibility view is linear, before display gamma or grain.
extern "C" {
    fn glReadBuffer(selector: u32);
}
fn read_ids() -> Vec<u16> {
    let _ = gl::read_target(6);
    // read_target leaves the G-buffer bound. Select only its identity plane,
    // then restore the normal albedo attachment for subsequent reads.
    unsafe { glReadBuffer(0x8ce2) };
    let ids = gl::read_target(6).2;
    unsafe { glReadBuffer(0x8ce0) };
    assert_eq!(gl::check(), 0);
    ids.as_chunks::<4>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect()
}
fn read_sun() -> Vec<u8> {
    let raw = gl::read_target(19).2;
    assert_eq!(gl::check(), 0);
    raw.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
}
fn floor(a: &Actor) -> bool {
    a.kind == kind::BOX
        && (a.pos.y + 0.5 * a.size.y).abs() < 0.0001
        && (a.size.x - 1.411).abs() < 0.001
}
fn steps(a: &Actor) -> bool {
    a.kind == kind::BOX && (a.size.y - 0.156).abs() < 1e-4 && a.size.x > 10.
}
fn select(e: &Engine, test: impl Fn(&Actor) -> bool) -> Vec<bool> {
    let mut ids = vec![false; 65536];
    for a in &e.scene.actors {
        if test(a) {
            ids[a.id as usize] = true
        }
    }
    ids
}

#[derive(Default, Clone, Copy)]
struct Score {
    pixels: u64,
    error: f64,
    intersection: u64,
    union: u64,
    shaded: u64,
    shadow_sum: f64,
    dark_n: u64,
    dark_sum: f64,
    gap_n: u64,
    gap_sum: f64,
}
impl Score {
    fn add(&mut self, covered: f64, rendered: f64, d: f32) {
        self.pixels += 1;
        self.error += (covered - rendered).abs();
        let a = covered >= 0.5;
        let b = rendered >= 0.5;
        self.intersection += u64::from(a && b);
        self.union += u64::from(a || b);
        self.shaded += u64::from(a);
        self.shadow_sum += rendered;
        if d <= 0.010 {
            self.dark_n += 1;
            self.dark_sum += rendered;
        } else if d >= PITCH * 0.5 - 0.010 {
            self.gap_n += 1;
            self.gap_sum += rendered;
        }
    }
    fn write(self, out: &mut BufWriter<File>, name: &str, p: Profile, side: &str) -> Result<()> {
        if self.pixels == 0 {
            return Ok(());
        }
        let mae = self.error / self.pixels as f64;
        let iou = self.intersection as f64 / self.union.max(1) as f64;
        let contrast =
            self.dark_sum / self.dark_n.max(1) as f64 - self.gap_sum / self.gap_n.max(1) as f64;
        let avg = self.shadow_sum / self.pixels as f64;
        writeln!(
            out,
            "{name},{},{side},{},{},{},{},{mae:.7},{iou:.7},{avg:.7},{},{},{contrast:.7}",
            p.name(),
            self.pixels,
            self.shaded,
            self.intersection,
            self.union,
            self.dark_n,
            self.gap_n
        )?;
        Ok(())
    }
}
const BINS: usize = 64;
struct View {
    name: &'static str,
    az: f32,
    el: f32,
    camera: Camera,
}

/// Cast a 4×4 array of subpixel rays onto the actual horizontal receiver.
/// Projecting a rectangular slat along sunlight widens its shadow by
/// the slat height multiplied by the absolute horizontal slope of the ray.
fn analyze(
    view: &View,
    e: &Engine,
    metrics: &mut BufWriter<File>,
    curve: &mut BufWriter<File>,
    a: &[u8],
    b: &[u8],
) -> Result<()> {
    let ids = read_ids();
    let receiver = select(e, floor);
    let canopy = e.scene.actors.iter().find(|a| a.kind == CANOPY).unwrap();
    let sun = sunlight(&e.scene.settings);
    let slope = sun / sun.y;
    let center = canopy.pos - slope * canopy.pos.y;
    let half = (WIDTH + HEIGHT * slope.x.abs()) * 0.5;
    let [right, up, back] = view.camera.axes();
    let eye = view.camera.pos;
    let pitch = 2. * (view.camera.fov.to_radians() * 0.5).tan() / H as f32;
    let dx = right * pitch;
    let dy = up * pitch;
    let mut scores = [[Score::default(); 3]; 2];
    let mut bins = [(0u64, [0f64; 3]); BINS];
    let floor_at = |ray: V3| eye - ray * (eye.y / ray.y);
    for (i, &id) in ids.iter().enumerate() {
        if !receiver[id as usize] {
            continue;
        }
        let ray = dx * ((i % W) as f32 + 0.5 - W as f32 * 0.5)
            + dy * ((i / W) as f32 + 0.5 - H as f32 * 0.5)
            - back;
        let point = floor_at(ray);
        // Keep only tile interiors and complete slat periods. Reject both
        // ends of the slats and every cross-brace plus a 10 cm guard.
        let z = point.z - center.z;
        if z.abs() > LENGTH * 0.5 - 0.18
            || [-3.06, 0., 3.06].iter().any(|offset| {
                let cross = offset + 0.09 * slope.z;
                (z - cross).abs() < 0.0415 + 0.060 * slope.z.abs() + 0.1
            })
        {
            continue;
        }
        if [point.x, point.z]
            .iter()
            .any(|v| (v - (v / 1.42).round() * 1.42).abs() > 0.68)
        {
            continue;
        }
        let x = (point.x - center.x) / PITCH;
        let k = x.round();
        if k.abs() > 30. {
            continue;
        }
        let frac = x - k;
        let mut blocked = 0u32;
        for v in [-0.375, -0.125, 0.125, 0.375] {
            for u in [-0.375, -0.125, 0.125, 0.375] {
                let target = floor_at(ray + dx * u + dy * v);
                let dist = target.x - center.x;
                if (dist - (dist / PITCH).round() * PITCH).abs() <= half {
                    blocked += 1
                }
            }
        }
        let reference = blocked as f64 / 16.;
        let coverage = [1. - a[i] as f64 / 255., 1. - b[i] as f64 / 255.];
        let index = (((frac + 0.5) * BINS as f32) as usize).min(BINS - 1);
        let (count, sum) = &mut bins[index];
        *count += 1;
        sum[0] += reference;
        for j in 0..2 {
            sum[j + 1] += coverage[j];
            for group in [0, if k < 0. { 1 } else { 2 }] {
                scores[j][group].add(reference, coverage[j], frac.abs() * PITCH)
            }
        }
    }
    for (j, p) in PROFILES.iter().enumerate() {
        assert!(scores[j][0].pixels > 1000);
        for (k, name) in ["all", "left", "right"].iter().enumerate() {
            scores[j][k].write(metrics, view.name, *p, name)?;
        }
    }
    for (bin, (n, sum)) in bins.iter().enumerate() {
        let mm = 1000. * PITCH * ((bin as f32 + 0.5) / BINS as f32 - 0.5);
        let [reference, off, on] = sum.map(|t| t / (*n).max(1) as f64);
        writeln!(
            curve,
            "{},{bin},{mm:.4},{n},{reference:.7},{off:.7},{on:.7}",
            view.name
        )?;
    }
    Ok(())
}
/// A turn of the mobile changes only the moving depth map. Count its
/// shadows on unchanged receiver IDs so the moving mesh itself is excluded.
fn check_motion(study: &Study, e: &mut Engine) -> Result<()> {
    let mut csv = BufWriter::new(File::create(study.out.join("motion.csv"))?);
    writeln!(csv, "profile,receivers,changed_ge_8,peak,static_redraws")?;
    let receiver = select(e, |a| floor(a) || steps(a));
    e.scene.camera = Camera::new(v(-3.85, 3.8, 1.02), v(-2.3, 0.46, -4.0), 48.);
    for profile in PROFILES {
        profile.reset(e, false);
        drive(e, study.source, 15.);
        for _ in 0..28 {
            e.draw()
        }
        let ids = read_ids();
        let initial = read_sun();
        drive(e, study.source, 105.);
        e.draw();
        let next = read_ids();
        let moved = read_sun();
        let (mut n, mut changed, mut peak) = (0, 0, 0);
        for i in 0..ids.len() {
            if ids[i] == next[i] && receiver[ids[i] as usize] {
                n += 1;
                let d = initial[i].abs_diff(moved[i]);
                peak = peak.max(d);
                if d >= 8 {
                    changed += 1;
                }
            }
        }
        writeln!(
            csv,
            "{},{n},{changed},{peak},{}",
            profile.name(),
            stats(e).drawn
        )?;
    }
    drive(e, study.source, 15.);
    Ok(csv.flush()?)
}

pub fn quality(study: &Study, e: &mut Engine, images: &mut Images) -> Result<()> {
    // Capture matched, fully shaded frames, including the complete caster set.
    let mut control = None;
    let mut history = BufWriter::new(File::create(study.out.join("warmup.csv"))?);
    writeln!(history, "profile,frame,{}", COLUMNS)?;
    e.scene.camera = study.home;
    e.options.debug = 0;
    drive(e, study.source, 15.);
    for p in PROFILES {
        p.reset(e, true);
        for n in 1..=48 {
            e.draw();
            let counts = stats(e);
            writeln!(
                history,
                "{},{n},{}",
                p.name(),
                format_stats(&counts, &counts)
            )?;
        }
        let name = format!("court-{}", p.name());
        let shot = Shot::read();
        Images::capture(study, &name, &shot)?;
        if let Some(baseline) = &control {
            images.compare(&[FULL], ("court-off", baseline), ("court-on", &shot))?;
        } else {
            control = Some(shot)
        }
    }
    history.flush()?;
    e.options.debug = 6;
    check_motion(study, e)?;
    let normal = View {
        name: "home",
        camera: study.home,
        az: e.scene.settings[field::SUN_AZ],
        el: e.scene.settings[field::SUN_EL],
    };
    let offset = |name, sign: f32, el| View {
        name,
        az: 134. * sign,
        el,
        camera: Camera::new(v(-0.2 * sign, 2.1, 4.95), v(-1.8 * sign, 0., 1.3), 52.),
    };
    let views = [
        normal,
        offset("left", 1., 44.),
        offset("right", -1., 44.),
        offset("high-left", 1., 58.),
        offset("high-right", -1., 58.),
    ];
    // Other objects still occlude the camera. Exclude their cast shadows to
    // isolate the canopy, whose physical shadow we can compute independently.
    for a in &mut e.scene.actors {
        if a.kind != CANOPY {
            a.flags |= NO_SHADOW
        }
    }
    let mut rows = BufWriter::new(File::create(study.out.join("slats.csv"))?);
    let mut curve = BufWriter::new(File::create(study.out.join("profile.csv"))?);
    writeln!(rows,"view,profile,side,pixels,reference_shadow,intersection,union,mae,iou,mean_shadow,slat_core,gap_core,contrast")?;
    writeln!(curve, "view,bin,offset_mm,pixels,reference,off,on")?;
    for view in views {
        e.scene.camera = view.camera;
        e.scene.settings[field::SUN_AZ] = view.az;
        e.scene.settings[field::SUN_EL] = view.el;
        let mut results = Vec::new();
        for p in PROFILES {
            p.reset(e, false);
            let frames = if p == Profile::On { 25 } else { 1 };
            for _ in 0..frames {
                e.draw()
            }
            let s = stats(e);
            assert_eq!(s.drawn, 0);
            if p == Profile::On {
                assert!(s.requested > 0 && s.hits == s.requested)
            }
            if study.captures {
                Images::capture(
                    study,
                    &format!("slats-{}-{}", view.name, p.name()),
                    &Shot::read(),
                )?;
            }
            results.push(read_sun());
        }
        analyze(&view, e, &mut rows, &mut curve, &results[0], &results[1])?;
    }
    rows.flush()?;
    curve.flush()?;
    Ok(())
}
