//! An isolated CPU benchmark for the exact culling routine used by Schwartz.
//! Build without the desktop feature. No graphics device is required.
use schwartz::culling::{Bounds, Index};
#[cfg(not(feature = "desktop"))]
use schwartz::engine::{benchmark_pose, Engine};
use schwartz::math::*;
#[cfg(not(feature = "desktop"))]
use schwartz::scene::Scene;
use std::fs::File;
use std::hint::black_box;
use std::io::{BufWriter, Read, Write};
use std::time::Instant;

fn generate(_path: &str) -> std::io::Result<()> {
    #[cfg(feature = "desktop")]
    return Err(std::io::Error::other(
        "Build this tool without desktop graphics.",
    ));
    #[cfg(not(feature = "desktop"))]
    {
        let engine = Engine::new(Scene::new(0));
        let spheres: Vec<_> = engine.renderer.visibility.scenery_bounds().collect();
        let frames = 360u32;
        let mut file = BufWriter::new(File::create(_path)?);
        file.write_all(b"SCV1")?;
        file.write_all(&(spheres.len() as u32).to_le_bytes())?;
        file.write_all(&frames.to_le_bytes())?;
        let mut row = |a: [f32; 4]| -> std::io::Result<()> {
            for x in a {
                file.write_all(&x.to_le_bytes())?;
            }
            Ok(())
        };
        for s in &spheres {
            row(s.center.with(s.radius))?;
        }
        for frame in 0..frames {
            let camera = benchmark_pose(engine.scene.camera, frame as f32 / frames as f32);
            let f = Frustum::new(camera.matrices(16. / 9., [0., 0.]).0);
            for plane in &f.0 {
                row(plane.n.with(plane.d))?;
            }
        }
        println!(
            "Generated {} sphere bounds and {} camera frames",
            spheres.len(),
            frames
        );
        file.flush()
    }
}
fn read(path: &str) -> std::io::Result<(Vec<Bounds>, Vec<Frustum>)> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header)?;
    let n = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let m = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
    if &header[..4] != b"SCV1"
        || n > 2_000_000
        || m > 10000
        || n == 0
        || m == 0
        || file.metadata()?.len() != 12 + (n + 6 * m) as u64 * 16
    {
        return Err(std::io::Error::other("Invalid scene bounds file"));
    }
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    let mut words = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b));
    let mut row = || {
        [
            words.next().unwrap(),
            words.next().unwrap(),
            words.next().unwrap(),
            words.next().unwrap(),
        ]
    };
    let bounds = (0..n)
        .map(|_| {
            let r = row();
            Bounds {
                center: V3::from(&r),
                radius: r[3],
            }
        })
        .collect();
    let cameras = (0..m)
        .map(|_| {
            Frustum(std::array::from_fn(|_| {
                let r = row();
                Plane {
                    n: V3::from(&r),
                    d: r[3],
                }
            }))
        })
        .collect();
    Ok((bounds, cameras))
}

fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "--generate" {
        return generate(&args[1]);
    }
    if args.len() < 2 {
        eprintln!("Usage: visibility_bench --generate relay.bin\n       visibility_bench relay.bin results-prefix [orbits] [flat]");
        std::process::exit(2);
    }
    let (objects, frames) = read(&args[0])?;
    let orbits = args
        .get(2)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(15);
    let flat = args.get(3).is_some_and(|s| s == "flat");
    let mut index = Index::default();
    index.rebuild(&objects, |s| *s);
    let mut csv = BufWriter::new(File::create(format!("{}.csv", args[1]))?);
    let mut out = BufWriter::new(File::create(format!("{}.mask", args[1]))?);
    writeln!(csv, "frame,visible,id_sum")?;
    let mut expected = 0u64;
    let mut mask = vec![0u8; objects.len().div_ceil(8)];
    for (i, f) in frames.iter().enumerate() {
        mask.fill(0);
        let mut count = 0;
        let mut sum = 0u64;
        index.visit(f, |k| {
            mask[k / 8] |= 1 << (k % 8);
            count += 1;
            sum += k as u64 + 1;
        });
        expected += count;
        // Auditing every bit with the direct scalar reference happens once,
        // outside the timing interval.
        for (k, b) in objects.iter().enumerate() {
            assert_eq!(
                mask[k / 8] & (1 << (k % 8)) != 0,
                f.visible(b.center, b.radius)
            );
        }
        out.write_all(&mask)?;
        writeln!(csv, "{i},{count},{sum}")?;
    }
    csv.flush()?;
    out.flush()?;
    println!(
        "objects,{}\nframes,{}\nvisible,{}",
        objects.len(),
        frames.len(),
        expected
    );
    for lap in 0..orbits + 3 {
        let mut total = 0u64;
        let start = Instant::now();
        if flat {
            for f in black_box(&frames) {
                for b in &objects {
                    total += f.visible(b.center, b.radius) as u64;
                }
            }
        } else {
            for f in black_box(&frames) {
                index.visit(f, |_| total += 1);
            }
        }
        black_box(total);
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(total, expected);
        if lap >= 3 {
            println!("orbit_ms,{elapsed:.6}");
        }
    }
    Ok(())
}
