//! Build a terrain hierarchy, audit every page and measure traversal.
//! See docs/clusters.md for command lines and measurement scope.
use schwartz::{
    cluster::{build_with, BuildOptions, Catalog, Cut, View},
    math::{v, Frustum, M4, X, Y, Z},
    mesh::{Mesh, BASE},
};
use std::time::Instant;
#[path = "cluster_bench/quality.rs"]
mod quality;

fn grid(n: u32) -> Mesh {
    let edge = (n + 1) as usize;
    let mut m = Mesh::empty(edge * edge, 6 * n as usize * n as usize);
    for j in 0..=n {
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let w = j as f32 / n as f32;
            let x = (u - 0.5) * 256.;
            let z = (w - 0.5) * 256.;
            let h = 3.2 * (x * 0.107).sin() * (z * 0.082).cos()
                + 5.3 * (x * 0.042 - z * 0.068).cos()
                + 0.25 * (x * 0.632 + z * 0.71).sin()
                + 0.042 * (x * 3.1).cos() * (z * 3.8).cos();
            let k = m.vertex(v(x, h, z), Y, [u, w], BASE);
            if i > 0 && j > 0 {
                let d = n + 1;
                m.quad(k - d - 1, k - 1, k, k - d);
            }
        }
    }
    m.normals();
    m
}
#[cfg(feature = "models")]
fn model(path: &str) -> Result<Mesh, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.starts_with(b"glTF") {
        schwartz::model::from_glb(&bytes)
    } else {
        schwartz::model::from_obj(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
    }
}
#[cfg(not(feature = "models"))]
fn model(_: &str) -> Result<Mesh, String> {
    Err("Enable --features clusters,models for OBJ and GLB input".into())
}

fn proxy_data(mesh: Mesh, name: &str) -> Result<Vec<u8>, String> {
    if name.ends_with(".obj") {
        use std::fmt::Write;
        let mut obj = String::new();
        for p in &mesh.verts {
            writeln!(obj, "v {} {} {}", p.p.x, p.p.y, p.p.z).unwrap();
            writeln!(obj, "vn {} {} {}", p.n.x, p.n.y, p.n.z).unwrap();
            writeln!(obj, "vt {} {}", p.uv[0], p.uv[1]).unwrap();
        }
        for f in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = f.map(|i| i + 1);
            writeln!(obj, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}").unwrap();
        }
        return Ok(obj.into_bytes());
    }
    if !name.ends_with(".scw") {
        return Err("Use .scw or .obj for the proxy".into());
    }
    #[cfg(feature = "levels")]
    {
        use schwartz::{
            level::Level,
            math::{ONE, ZERO},
            scene::{field, Actor, Camera, GHOST},
            terrain::STAGE,
        };
        let mut level = Level::new(STAGE, 0);
        let (center, extent) = mesh.bounds();
        let kind = level.register(mesh)?;
        let mut actor = Actor::new(kind, ZERO);
        actor.body = GHOST;
        actor.mat.color = ONE;
        actor.mat.rough = 0.63;
        level.scene.spawn(actor)?;
        let eye = center + v(0.52, 0.28, 1.).norm() * (extent.len().max(0.1) * 2.6);
        level.scene.camera = Camera::new(eye, center, 48.);
        level.scene.settings[field::FLY] = 1.;
        level.encode()
    }
    #[cfg(not(feature = "levels"))]
    Err("Enable --features clusters,levels for .scw output".into())
}
fn save(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::{fs::OpenOptions, io::Write};
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?
        .write_all(bytes)?;
    println!("Wrote {path}");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut n = 256;
    let mut cfg = BuildOptions::default();
    let mut input = None;
    let mut output = None;
    let mut proxy = None;
    let mut smooth = false;
    let mut compact = false;
    let mut audit = None;
    while let Some(key) = args.next() {
        match key.as_str() {
            "--grid" => n = args.next().ok_or("Expected --grid cells")?.parse()?,
            "--leaf" => cfg.leaf_triangles = args.next().ok_or("Expected --leaf count")?.parse()?,
            "--no-weld" => cfg.weld = false,
            "--weld" => smooth = true,
            "--compact" => compact = true,
            "--audit" => audit = Some(false),
            "--audit-all" => audit = Some(true),
            "--proxy" => proxy = Some(args.next().ok_or("Expected --proxy root.scw or root.obj")?),
            "--model" => input = Some(args.next().ok_or("Expected --model path.obj or path.glb")?),
            "--out" => output = Some(args.next().ok_or("Expected --out output.scmesh")?),
            "--help" | "-h" => {
                println!("cluster_bench [--grid cells | --model input.glb] [--leaf count] [--weld | --no-weld] [--compact] [--audit | --audit-all] [--out file.scmesh] [--proxy root.scw | root.obj]");
                return Ok(());
            }
            _ => return Err(format!("Unknown option {key}").into()),
        }
    }
    if !(1..=2048).contains(&n) {
        return Err("Grid edge must be between 1 and 2048".into());
    }
    let source = if let Some(path) = input.as_deref() {
        model(path)?
    } else {
        grid(n)
    };
    let source = if smooth {
        if !cfg.weld {
            return Err("Select only one welding mode".into());
        }
        cfg.weld = false;
        schwartz::cluster::triplanar(&source)?
    } else {
        source
    };
    let original = std::mem::size_of_val(source.verts.as_slice())
        + std::mem::size_of_val(source.indices.as_slice());
    let t = Instant::now();
    let bytes = if compact {
        schwartz::cluster::build_compact(&source, cfg)?
    } else {
        build_with(&source, cfg)?
    };
    let build_ms = t.elapsed().as_secs_f64() * 1000.;
    let prefix = Catalog::prefix_len(&bytes[..64])?;
    let t = Instant::now();
    let catalog = Catalog::parse(&bytes[..prefix])?;
    let parse_ms = t.elapsed().as_secs_f64() * 1000.;
    let root = &catalog.nodes[0];
    println!(
        "{} vertices, {} triangles, {} bytes unpacked",
        source.verts.len(),
        catalog.source_triangles,
        original
    );
    println!("{} pages in {} levels, {} stored bytes including {} directory bytes ({:.1}% of raw geometry)",catalog.nodes.len(),
        catalog.nodes.iter().map(|n|n.depth).max().unwrap()+1,bytes.len(),prefix,100.*bytes.len() as f64/original as f64);
    println!(
        "Build {build_ms:.2} ms, parse {parse_ms:.3} ms, first draw {} bytes with {} triangles",
        root.range().end,
        root.triangles
    );
    let t = Instant::now();
    let mut total = 0;
    for id in 0..catalog.nodes.len() {
        let page = catalog.mesh(id as u32, &bytes)?;
        total += page.indices.len() / 3;
    }
    println!(
        "Decoded {} triangles across all levels in {:.2} ms, largest page {} bytes",
        total,
        t.elapsed().as_secs_f64() * 1000.,
        catalog.nodes.iter().map(|n| n.length).max().unwrap()
    );
    let mut cut = Cut::default();
    for d in [4., 2., 1., 0.5, 0.25, 0.1] {
        let eye = root.center + Z * (root.radius * d) + Y * (root.radius * 0.05);
        cut.update(
            &catalog,
            View {
                eye,
                focal_px: 720.,
                threshold: 2.,
                pages: 512,
                triangles: 120_000,
                frustum: None,
            },
            |_| true,
        );
        println!(
            "Distance {d:.2}R, {} draws, {} triangles, {} resident pages, {:.2} px estimated error",
            cut.draw.len(),
            cut.triangles,
            cut.keep.len(),
            cut.max_error_px
        );
    }
    let mut count = 0u64;
    let t = Instant::now();
    let mut draws = 0usize;
    for step in 0..1080 {
        let a = std::f32::consts::TAU * (step % 360) as f32 / 360.;
        let camera =
            root.center + (Z * (1. + a.sin() * 0.8) + X * (a.cos() * 0.8) + Y * 0.04) * root.radius;
        let z = (camera - root.center).norm();
        let x = Y.cross(z).norm();
        let v = M4::view(camera, x, z.cross(x), z);
        let (p, _) = M4::perspective(0.9272952, 16. / 9., 0.01, 4096., [0.; 2]);
        let f = Frustum::new(p * v);
        cut.update(
            &catalog,
            View {
                eye: camera,
                frustum: Some(&f),
                focal_px: 720.,
                threshold: 2.,
                triangles: 120_000,
                pages: 512,
            },
            |_| true,
        );
        count += u64::from(cut.triangles);
        draws += cut.draw.len();
    }
    println!("Resident traversal over 1080 camera poses, {:.2} us per view, {} triangles and {} pages per view",
        t.elapsed().as_secs_f64()*1e6/1080.,count/1080,draws/1080);
    if let Some(full) = audit {
        quality::check(&source, &catalog, &bytes, full)?;
    }
    if let Some(path) = proxy {
        let proxy = proxy_data(catalog.mesh(0, &bytes)?, &path)?;
        save(&path, &proxy)?;
    }
    if let Some(path) = output {
        save(&path, &bytes)?;
    }
    Ok(())
}
