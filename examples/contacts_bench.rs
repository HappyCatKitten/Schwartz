//! Spherical area queries against the actual static world bounds.
//! Excludes acceleration structures, graphics and physics integration.
use schwartz::math::*;
use schwartz::physics::sphere_aabb;
use std::fs::File;
use std::hint::black_box;
use std::io::{BufWriter, Read, Write};
use std::time::Instant;

#[cfg(not(feature = "desktop"))]
fn generate(path: &str) -> std::io::Result<()> {
    use schwartz::{engine::Engine, scene::Scene};
    let engine = Engine::new(Scene::new(0));
    let boxes: Vec<_> = engine.renderer.visibility.scenery_boxes().collect();
    let mut out = BufWriter::new(File::create(path)?);
    let count = 360u32;
    out.write_all(b"SCB1")?;
    out.write_all(&(boxes.len() as u32).to_le_bytes())?;
    out.write_all(&count.to_le_bytes())?;
    let mut values = |data: &[f32]| -> std::io::Result<_> {
        for n in data {
            out.write_all(&n.to_le_bytes())?;
        }
        Ok(())
    };
    for (lo, hi) in &boxes {
        values(&lo.array())?;
        values(&hi.array())?;
    }
    for i in 0..count {
        let a = i as f32 * TAU / count as f32;
        let x = 14. * a.cos() + 4. * (3. * a).sin();
        let z = 8. + 15. * a.sin();
        let y = engine.scene.ground.height(x, z) + 0.4 + 1.24 * (3. * a).cos().abs();
        values(&[x, y, z, 1. + 9. * (2. * a).sin().powi(2)])?;
    }
    println!(
        "Generated {} world boxes and {count} area queries",
        boxes.len()
    );
    out.flush()
}
fn main() -> std::io::Result<()> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    #[cfg(not(feature = "desktop"))]
    if a.len() == 2 && a[0] == "--generate" {
        return generate(&a[1]);
    }
    if a.len() < 2 {
        return Err(std::io::Error::other(
            "Expected contacts.bin result-prefix [iterations]",
        ));
    }
    let mut file = File::open(&a[0])?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header)?;
    let n = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let m = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
    if &header[..4] != b"SCB1"
        || n > 2_000_000
        || m > 10000
        || n == 0
        || m == 0
        || file.metadata()?.len() != 12 + (n * 24 + m * 16) as u64
    {
        return Err(std::io::Error::other("Invalid scene bounds"));
    }
    let iters = a.get(2).and_then(|v| v.parse::<usize>().ok()).unwrap_or(15);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let mut vals = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v));
    let mut next = || vals.next().unwrap();
    let bounds: Vec<_> = (0..n)
        .map(|_| (v(next(), next(), next()), v(next(), next(), next())))
        .collect();
    let queries: Vec<_> = (0..m)
        .map(|_| (v(next(), next(), next()), next()))
        .collect();
    let mut csv = BufWriter::new(File::create(format!("{}.csv", a[1]))?);
    let mut out = BufWriter::new(File::create(format!("{}.mask", a[1]))?);
    writeln!(csv, "frame,visible,id_sum")?;
    let mut mask = vec![0u8; n.div_ceil(8)];
    let mut expected = 0u64;
    for (i, &(p, r)) in queries.iter().enumerate() {
        let mut count = 0u64;
        let mut sum = 0u64;
        mask.fill(0);
        for (k, &(lo, hi)) in bounds.iter().enumerate() {
            if sphere_aabb(p, r * r, lo, hi) {
                mask[k / 8] |= 1 << (k % 8);
                count += 1;
                sum += k as u64 + 1;
            }
        }
        out.write_all(&mask)?;
        writeln!(csv, "{i},{count},{sum}")?;
        expected += count;
    }
    csv.flush()?;
    out.flush()?;
    println!("objects,{n}\nframes,{m}\nvisible,{expected}");
    for i in 0..iters + 3 {
        let mut total = 0u64;
        let t = Instant::now();
        for &(center, r) in black_box(&queries) {
            let r2 = r * r;
            for &(lo, hi) in &bounds {
                total += sphere_aabb(center, r2, lo, hi) as u64;
            }
        }
        black_box(total);
        let ms = t.elapsed().as_secs_f64() * 1000.;
        assert_eq!(total, expected);
        if i >= 3 {
            println!("orbit_ms,{ms:.6}");
        }
    }
    Ok(())
}
