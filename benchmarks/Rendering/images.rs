//! Metrics on final 8-bit RGB output. All image reads are outside timed loops.
use super::*;

#[derive(Clone, Copy)]
pub struct Region {
    pub name: &'static str,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}
pub const FULL: Region = Region {
    name: "full",
    x: 0,
    y: 0,
    w: W,
    h: H,
};
// Same patches as tests/radiance_web.mjs, at twice its width and height.
// Coordinates start at the upper left and exclude the silhouettes.
#[cfg(not(feature = "court"))]
pub const MATTE: Region = Region {
    name: "matte",
    x: 264,
    y: 300,
    w: 104,
    h: 96,
};
#[cfg(not(feature = "court"))]
pub const CHROME: Region = Region {
    name: "chrome",
    x: 572,
    y: 236,
    w: 116,
    h: 92,
};

impl Region {
    fn pixels(self) -> impl Iterator<Item = (usize, usize)> {
        (self.y..self.y + self.h).flat_map(move |y| {
            (self.x..self.x + self.w).map(move |x| (x, ((H - 1 - y) * W + x) * 4))
        })
    }
    fn count(self) -> usize {
        self.w * self.h
    }
}
pub struct Shot(Vec<u8>);
impl Shot {
    pub fn read() -> Self {
        let (w, h, pixels) = gl::readback();
        assert_eq!((w as usize, h as usize, pixels.len()), (W, H, W * H * 4));
        assert_eq!(gl::check(), 0);
        Self(pixels)
    }
    /// Mean RGB and centroid of red excess in screen coordinates. A value
    /// of -1 indicates a patch with no red excess to localize.
    #[cfg(not(feature = "court"))]
    pub fn mean(&self, region: Region) -> ([f64; 3], f64) {
        let mut sum = [0u64; 3];
        let (mut center, mut weight) = (0u64, 0u64);
        for (x, i) in region.pixels() {
            let rgb = &self.0[i..i + 3];
            for channel in 0..3 {
                sum[channel] += rgb[channel] as u64;
            }
            let delta = (2 * rgb[0] as u64).saturating_sub(rgb[1] as u64 + rgb[2] as u64);
            weight += delta;
            center += delta * x as u64;
        }
        let centroid = if weight > 0 {
            center as f64 / weight as f64
        } else {
            -1.
        };
        (sum.map(|n| n as f64 / region.count() as f64), centroid)
    }
    fn save(&self, path: &Path) -> Result<()> {
        let mut file = BufWriter::new(File::create(path)?);
        write!(file, "P6\n{W} {H}\n255\n")?;
        for row in self.0.as_chunks::<{ W * 4 }>().0.iter().rev() {
            for pixel in row.as_chunks::<4>().0 {
                file.write_all(&pixel[..3])?;
            }
        }
        file.flush()?;
        Ok(())
    }
}

pub struct Images {
    out: BufWriter<File>,
}
impl Images {
    pub fn new(study: &Study) -> Result<Self> {
        let mut out = BufWriter::new(File::create(study.out.join("differences.csv"))?);
        writeln!(
            out,
            "a,b,region,pixels,changed,changed_ge_8,mae,p95_max,max"
        )?;
        Ok(Self { out })
    }
    pub fn finish(mut self) -> Result<()> {
        Ok(self.out.flush()?)
    }
    pub fn capture(study: &Study, name: &str, shot: &Shot) -> Result<()> {
        if study.captures {
            shot.save(&study.out.join(format!("{name}.ppm")))?;
        }
        Ok(())
    }
    pub fn compare(
        &mut self,
        regions: &[Region],
        a: (&str, &Shot),
        b: (&str, &Shot),
    ) -> Result<()> {
        for &roi in regions {
            let mut histogram = [0usize; 256];
            let mut sum = 0u64;
            for (_, i) in roi.pixels() {
                let mut max = 0;
                for c in 0..3 {
                    let d = a.1 .0[i + c].abs_diff(b.1 .0[i + c]);
                    sum += d as u64;
                    max = max.max(d);
                }
                histogram[max as usize] += 1;
            }
            let n = roi.count();
            let changed = n - histogram[0];
            let high = histogram[8..].iter().sum::<usize>();
            let mae = sum as f64 / (n * 3) as f64;
            let peak = histogram.iter().rposition(|&count| count != 0).unwrap();
            let mut count = 0;
            let p95 = histogram
                .iter()
                .position(|v| {
                    count += v;
                    count * 100 >= n * 95
                })
                .unwrap();
            writeln!(
                self.out,
                "{},{},{},{n},{changed},{high},{mae:.6},{p95},{peak}",
                a.0, b.0, roi.name
            )?;
        }
        Ok(())
    }
    #[cfg(not(feature = "court"))]
    pub fn orbit(&mut self, study: &Study, engine: &mut Engine) -> Result<()> {
        let path = experiment::ORBIT;
        let poses = path.poses(study.home);
        let mut baseline = Vec::new();
        let frames = [0, 45, 90, 135, 179];
        for profile in PROFILES {
            profile.reset(engine, true);
            for (i, pose) in poses.iter().enumerate() {
                pose.apply(engine, None);
                engine.draw();
                gl::sync();
                assert_eq!(gl::check(), 0);
                if let Some(frame) = i.checked_sub(path.warmup) {
                    if let Some(slot) = frames.iter().position(|&n| n == frame) {
                        let shot = Shot::read();
                        let name = format!("orbit-{}-{frame:03}", profile.name());
                        Self::capture(study, &name, &shot)?;
                        if profile == Profile::Off {
                            baseline.push((name, shot));
                        } else {
                            self.compare(
                                &[FULL],
                                (&baseline[slot].0, &baseline[slot].1),
                                (&name, &shot),
                            )?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
