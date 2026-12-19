use super::*;
type Image = Vec<[u8; 4]>;
const PIXELS: usize = W * H;
extern "C" {
    fn glReadBuffer(src: u32);
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, ptr: *mut u8);
}
fn draw(r: &mut Runner, path: PathKind, i: i32) -> Image {
    r.apply(path.pose(i));
    r.e.draw();
    let (w, h, pixels) = gl::readback();
    r.check();
    assert_eq!((w as u32, h as u32), r.mode.output());
    pixels.as_chunks::<4>().0.to_vec()
}
// Supersampled display-space reference and actual ownership from the
// unjittered high-resolution G-buffer. Alpha is repurposed as a wheel mask.
fn reference(r: &mut Runner, path: PathKind, i: i32) -> Image {
    let high = draw(r, path, i);
    let (w, h, mut owners) = gl::read_target(6);
    assert_eq!((w as usize, h as usize), (W * 2, H * 2));
    assert_eq!(owners.len(), 4 * w as usize * h as usize);
    // SAFETY: read_target bound this framebuffer and allocated four bytes
    // per pixel. RGBA8 rows are multiples of GL's default pack alignment.
    unsafe {
        glReadBuffer(0x8ce2);
        glReadPixels(0, 0, w, h, 0x1908, 0x1401, owners.as_mut_ptr());
        glReadBuffer(0x8ce0);
    }
    assert_eq!(gl::check(), 0);
    let mut image = Vec::with_capacity(PIXELS);
    let ids = owners.as_chunks::<4>().0;
    for y in 0..H {
        for x in 0..W {
            let k = y * W * 4 + x * 2;
            let mut sum = [2u16; 3];
            let mut hit = 0;
            for j in [k, k + 1, k + 2 * W, k + 2 * W + 1] {
                for c in 0..3 {
                    sum[c] += high[j][c] as u16;
                }
                let a = ids[j];
                if u16::from_le_bytes([a[0], a[1]]) as u32 == WHEEL {
                    hit += 1;
                }
            }
            image.push([
                (sum[0] / 4) as u8,
                (sum[1] / 4) as u8,
                (sum[2] / 4) as u8,
                hit,
            ]);
        }
    }
    image
}
#[derive(Default)]
struct Error {
    total: u64,
    square: u64,
    bad: u64,
    wheel_n: u64,
    wheel: u64,
    revealed_n: u64,
    revealed: u64,
    delta: u64,
}
fn measure(a: &Image, b: &Image, old: Option<(&Image, &Image)>) -> Error {
    assert_eq!(a.len(), PIXELS);
    assert_eq!(b.len(), PIXELS);
    let mut m = Error::default();
    for i in 0..PIXELS {
        let px = a[i];
        let reference = b[i];
        let mut sum = 0u32;
        let mut square = 0u32;
        for c in 0..3 {
            let d = px[c].abs_diff(reference[c]) as u32;
            sum += d;
            square += d * d;
        }
        m.total += sum as u64;
        m.square += square as u64;
        m.bad += u64::from(sum > 3 * 8);
        if reference[3] != 0 {
            m.wheel_n += 1;
            m.wheel += sum as u64;
        }
        if let Some((before, prior)) = old {
            let prev = before[i];
            let p = prior[i];
            if reference[3] == 0 && p[3] != 0 {
                m.revealed_n += 1;
                m.revealed += sum as u64;
            }
            for c in 0..3 {
                let d = px[c] as i32 - prev[c] as i32;
                let truth = reference[c] as i32 - p[c] as i32;
                m.delta += d.abs_diff(truth) as u64;
            }
        }
    }
    m
}
fn shot(out: &Path, path: PathKind, mode: Mode, i: i32, image: &Image) -> Result<()> {
    let label = mode.label();
    let dir = out.join("Images");
    if i == 15 && matches!(path, Fixed | Mover | Together | Pan) {
        let rect = match path {
            Fixed => [240, 386, 800, 312],
            Pan => [70, 36, 480, 408],
            _ => [408, 96, 464, 432],
        };
        png::save(
            &dir.join(format!("{}-{label}.png", path.name())),
            image,
            rect,
        )?;
        if path == Fixed && mode == MODES[3] {
            png::save(&dir.join("Sundial.png"), image, [0, 0, W, H])?;
        }
    }
    Ok(())
}
pub fn study(r: &mut Runner, out: &Path, workload: &str) -> Result<()> {
    let smoke = workload == "smoke";
    let quick = workload == "quick75";
    let n = if smoke { 2 } else { N };
    let warm = if smoke { 3 } else { WARM };
    fs::create_dir(out.join("Images"))?;
    let mut ids = BufWriter::new(fs::File::create(out.join("references.csv"))?);
    writeln!(ids, "path,frame,rgb_and_mask_crc32")?;
    let mut f = BufWriter::new(fs::File::create(out.join("pixels.csv"))?);
    writeln!(f,"path,mode,frame,jump,forced_reset,history,detected_cut,tracked,moving,rejected,pixels,absolute_rgb,squared_rgb,bad_pixels,wheel_pixels,wheel_absolute_rgb,revealed_pixels,revealed_absolute_rgb,delta_pixels,delta_absolute_rgb,frame_hash")?;
    let paths = if quick { &PATHS[..4] } else { &PATHS[..] };
    let modes = if quick { &MODES[2..4] } else { &MODES[..] };
    for &path in paths {
        println!("Evaluating {}", path.name());
        r.begin(REFERENCE, path, warm);
        let refs: Vec<_> = (0..n).map(|i| reference(r, path, i)).collect();
        for (i, image) in refs.iter().enumerate() {
            writeln!(
                ids,
                "{},{},{:08x}",
                path.name(),
                i,
                png::checksum(image.as_flattened())
            )?;
        }
        ids.flush()?;
        if smoke {
            png::save(
                &out.join(format!("{}.png", path.name())),
                &refs[0],
                [0, 0, W, H],
            )?;
        } else {
            shot(out, path, REFERENCE, 15, &refs[15])?;
        }
        if workload == "references" {
            continue;
        }
        for &mode in modes {
            let mut sum = Error::default();
            let mut changes = 0;
            r.begin(mode, path, warm);
            let mut previous = None;
            for (i, b) in refs.iter().enumerate() {
                let p = path.pose(i as i32);
                let a = draw(r, path, i as i32);
                let older = if p.jump {
                    None
                } else {
                    previous.as_ref().map(|old| (old, &refs[i - 1]))
                };
                let m = measure(&a, b, older);
                // Hash only for regression comparisons of identical jump vs forced poses.
                let hash = if matches!(path, Cut | Reset) {
                    a.iter().fold(0x811c9dc5u32, |h, p| {
                        (h ^ u32::from_le_bytes(*p)).wrapping_mul(16777619)
                    })
                } else {
                    0
                };
                let s = r.e.renderer.motion.stats;
                let n_delta = if older.is_none() { 0 } else { PIXELS };
                sum.total += m.total;
                sum.square += m.square;
                sum.wheel += m.wheel;
                sum.wheel_n += m.wheel_n;
                sum.revealed += m.revealed;
                sum.revealed_n += m.revealed_n;
                sum.delta += m.delta;
                changes += n_delta as u64;
                writeln!(
                    f,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:08x}",
                    path.name(),
                    mode.label(),
                    i,
                    p.jump as u8,
                    p.reset as u8,
                    s.history as u8,
                    s.cut as u8,
                    s.tracked,
                    s.moving,
                    s.rejected,
                    PIXELS,
                    m.total,
                    m.square,
                    m.bad,
                    m.wheel_n,
                    m.wheel,
                    m.revealed_n,
                    m.revealed,
                    n_delta,
                    m.delta,
                    hash
                )?;
                shot(out, path, mode, i as i32, &a)?;
                previous = Some(a);
            }
            f.flush()?;
            let samples = n as f64 * PIXELS as f64 * 3.;
            let mae = sum.total as f64 / samples;
            let psnr = 10. * (255. * 255. * samples / sum.square as f64).log10();
            let ratio = |count: u64, area: u64, precision: usize| {
                if area == 0 {
                    return String::from("-");
                }
                format!("{:.*}", precision, count as f64 / (3. * area as f64))
            };
            println!(
                "{:8} {:10} MAE {:.3}   PSNR {:.2}   delta {}   wheel {}   revealed {}",
                path.name(),
                mode.label(),
                mae,
                psnr,
                ratio(sum.delta, changes, 3),
                ratio(sum.wheel, sum.wheel_n, 2),
                ratio(sum.revealed, sum.revealed_n, 2)
            );
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_and_revealed() {
        let mut a = vec![[13, 9, 47, 0]; PIXELS];
        let mut b = a.clone();
        b[3][3] = 4;
        b[4][3] = 1;
        a[3][0] = 4;
        let m = measure(&a, &b, None);
        assert_eq!((m.total, m.square, m.wheel, m.wheel_n), (9, 81, 9, 2));
        let m = measure(&b, &a, Some((&a, &b)));
        assert_eq!((m.delta, m.revealed_n, m.revealed), (18, 2, 9));
    }
}
