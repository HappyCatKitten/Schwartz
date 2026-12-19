use super::*;
const LEN: usize = W * H;
extern "C" {
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, pixels: *mut f32);
}
struct Shot {
    rgba: Vec<u8>,
    z: Vec<f32>,
}
fn frame() -> Shot {
    let pixels = gl::readback().2;
    let _ = gl::read_target(6);
    let mut z = vec![0.; LEN];
    unsafe {
        glReadPixels(0, 0, W as i32, H as i32, 0x1902, 0x1406, z.as_mut_ptr());
    }
    assert_eq!(gl::check(), 0);
    Shot { rgba: pixels, z }
}
impl Shot {
    fn save(&self, name: &str) {
        let mut f = BufWriter::new(fs::File::create(format!("{}.ppm", name)).unwrap());
        write!(f, "P6\n{W} {H}\n255\n").unwrap();
        for row in self.rgba.as_chunks::<{ W * 4 }>().0.iter().rev() {
            for p in row.as_chunks::<4>().0 {
                f.write_all(&p[..3]).unwrap();
            }
        }
        f.flush().unwrap();
    }
}
fn count(s: &Shot) -> usize {
    s.z.iter().filter(|&&z| z < 1.).count()
}
fn interior(s: &Shot, i: usize, r: usize) -> bool {
    let x = i % W;
    let y = i / W;
    if x < r || y < r || x + r >= W || y + r >= H {
        return false;
    }
    for off in y - r..=y + r {
        if s.z[off * W + x - r..=off * W + x + r].contains(&1.) {
            return false;
        }
    }
    true
}
fn stats(a: &Shot, b: &Shot) -> String {
    let mut um = 0;
    let mut both = 0;
    let mut miss = 0;
    let mut extra = 0;
    let mut holes = 0;
    let mut outlier = 0;
    let mut same = 0;
    let mut rgb = 0;
    let mut rgbmask = 0;
    let mut absdiff = [0usize; 256];
    let mut depth = [0usize; 2000];
    let mut depthmax = 0.0f32;
    let focal = (H as f32) * 0.5 / (24f32.to_radians().tan());
    for i in 0..LEN {
        let (oa, ob) = (a.z[i] < 1., b.z[i] < 1.);
        if !oa && !ob {
            continue;
        }
        um += 1;
        let mut d = 0;
        for c in 0..3 {
            let ad = a.rgba[i * 4 + c].abs_diff(b.rgba[i * 4 + c]) as usize;
            d = d.max(ad);
            rgb += ad;
            if oa && ob {
                rgbmask += ad;
            }
        }
        absdiff[d] += 1;
        same += (d == 0) as usize;
        if oa && ob {
            both += 1;
            let v = (a.z[i] - b.z[i]).abs() / (4150. / (4150. - 0.115) - b.z[i]) * focal;
            depthmax = depthmax.max(v);
            depth[((v * 10.).round() as usize).min(1999)] += 1;
        }
        if oa && !ob {
            miss += 1;
            if interior(a, i, 2) {
                holes += 1;
            }
        }
        if !oa && ob {
            extra += 1;
            if interior(b, i, 2) {
                outlier += 1;
            }
        }
    }
    let quantile = |hist: &[usize], n: usize, q: f64| {
        let rank = (n as f64 * q).ceil() as usize;
        let mut s = 0;
        for (i, &v) in hist.iter().enumerate() {
            s += v;
            if s >= rank {
                return i as f32;
            }
        }
        0.
    };
    let iou = both as f64 / um.max(1) as f64;
    let avg = rgb as f64 / (3. * um.max(1) as f64);
    let avgb = rgbmask as f64 / (3. * both.max(1) as f64);
    let p95 = quantile(&absdiff, um, 0.95);
    let p50d = quantile(&depth, both, 0.50) / 10.;
    let p95d = quantile(&depth, both, 0.95) / 10.;
    let p99d = quantile(&depth, both, 0.99) / 10.;
    format!("{um},{both},{miss},{extra},{holes},{outlier},{iou:.6},{avg:.4},{avgb:.4},{p95},{p50d},{p95d},{p99d},{depthmax:.2},{same}")
}

pub(super) fn study(e: &mut Engine, input: &Inputs) -> Result<(), Box<dyn std::error::Error>> {
    let center = input.center;
    let radius = input.radius;
    let axis = v(0.52, 0.28, 1.).norm();
    let shots = [
        ("default", input.camera),
        (
            "near",
            Camera::new(center + axis * (1.60 * radius), center, 48.),
        ),
        (
            "far",
            Camera::new(center + axis * (10. * radius), center, 48.),
        ),
        (
            "side",
            Camera::new(
                center + v(1., 0.22, -0.05).norm() * (1.37 * radius),
                center,
                48.,
            ),
        ),
        (
            "detail",
            Camera::new(
                center + axis * (0.95 * radius),
                center + X * (0.18 * radius),
                48.,
            ),
        ),
        (
            "rim",
            Camera::new(
                center + axis * (1.85 * radius),
                center + X * (1.20 * radius),
                48.,
            ),
        ),
        (
            "rear",
            Camera::new(
                center + v(-0.2, 0.36, -1.).norm() * (1.77 * radius),
                center,
                48.,
            ),
        ),
    ];
    let mut f = BufWriter::new(fs::File::create(input.out.join("pixels.csv"))?);
    writeln!(f,"profile,pose,frame,triangles,geometry_draws,drawn_pages,resident_pages,mesh_bytes,bytes_read,requested,fallbacks,limited,worst_error_px,union,intersection,miss,extra,miss_interior,extra_interior,iou,mae,matched_mae,p95_rgb,d50,d95,d99,dmax,exact")?;
    for (name, cam) in shots {
        let mut reference = None;
        for p in CASES {
            let start = e.renderer.visibility.virtual_geometry.stats().total_read;
            input.install(e, p)?;
            e.scene.camera = cam;
            let steps: &[usize] = match p {
                Profile::Original | Profile::Smooth => &[1],
                Profile::Leaves => &[FIXED_WARMUP],
                _ => &[1, 4, 22, FIXED_WARMUP],
            };
            let mut last = 0;
            for &stop in steps {
                for _ in last..stop {
                    e.draw();
                }
                last = stop;
                let snap = frame();
                assert!(count(&snap) > 0);
                let r = reference.as_ref().unwrap_or(&snap);
                let s = e.renderer.visibility.virtual_geometry.stats();
                let calls = if p.budget().is_some() {
                    s.draw_calls
                } else {
                    1
                };
                let read_bytes = s.total_read.saturating_sub(start);
                if let Some(b) = p.budget() {
                    assert!(s.resident <= b.pages && s.gpu_bytes <= b.bytes);
                    assert_eq!(s.faults, 0);
                    if stop == FIXED_WARMUP {
                        assert_eq!(s.requested, 0);
                    }
                }
                let metrics = stats(r, &snap);
                writeln!(
                    f,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{:.4},{}",
                    p.name(),
                    name,
                    stop,
                    e.renderer.stats.main_triangles,
                    calls,
                    s.drawn_pages,
                    s.resident,
                    input.bytes(p, s),
                    read_bytes,
                    s.requested,
                    s.fallbacks,
                    s.limited,
                    s.worst_error_px,
                    metrics
                )?;
                if input.captures
                    && (p == Profile::Original || stop == FIXED_WARMUP || name == "default")
                {
                    let path = input.out.join(format!("{name}-{}-{stop}", p.name()));
                    snap.save(&path.to_string_lossy());
                }
                if p == Profile::Original {
                    reference = Some(snap);
                }
            }
        }
        f.flush()?;
    }
    Ok(())
}
