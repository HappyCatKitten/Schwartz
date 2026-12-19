//! Native offscreen test for one streamed mesh at several working-set limits.
//! All paths share the same camera, geometry shader and material.
mod quality;
#[allow(dead_code)]
#[path = "../../native/window.rs"]
mod window;
use schwartz::{
    cluster::{triplanar, HEADER_BYTES, NODE_BYTES},
    engine::Engine,
    gpu::host as gl,
    level::Level,
    math::{v, ONE, TAU, V3, X, ZERO},
    mesh::Mesh,
    model::from_glb,
    scene::{kind::CUSTOM, Actor, Camera, GHOST},
    terrain::VOID,
    virtual_geometry::{Asset, Budget, Stats},
};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const W: usize = 1280;
const H: usize = 720;
const FRAMES: usize = 180;
const ROUNDS: usize = 3;
const FIXED_WARMUP: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Profile {
    Original,
    Smooth,
    Cache384,
    Cache96,
    Leaves,
}
const CASES: [Profile; 5] = [
    Profile::Original,
    Profile::Smooth,
    Profile::Cache384,
    Profile::Cache96,
    Profile::Leaves,
];
impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Smooth => "smooth",
            Self::Cache384 => "cache384",
            Self::Cache96 => "cache96",
            Self::Leaves => "leaves",
        }
    }
    fn budget(self) -> Option<Budget> {
        match self {
            Self::Original | Self::Smooth => None,
            Self::Cache384 => Some(Budget::default()),
            Self::Cache96 => Some(Budget {
                pages: 96,
                ..Default::default()
            }),
            Self::Leaves => Some(Budget {
                error_px: 0.,
                triangles: 2_000_000,
                pages: 4096,
                bytes: 128 << 20,
                uploads: 128,
                transfer_bytes: 4 << 20,
            }),
        }
    }
}

struct Inputs {
    glb: Mesh,
    smooth: Mesh,
    compact: PathBuf,
    center: V3,
    radius: f32,
    camera: Camera,
    out: PathBuf,
    captures: bool,
}
impl Inputs {
    fn load(
        model: &Path,
        compact: &Path,
        proxy: &Path,
        out: &Path,
        captures: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let glb = from_glb(&fs::read(model)?)?;
        let (center, extent) = glb.bounds();
        let radius = extent.len();
        let smooth = triplanar(&glb)?;
        let camera = Level::decode(&fs::read(proxy)?)?.scene.camera;
        let asset = Asset::open(compact)?;
        let n = asset.catalog().nodes.len();
        let root = &asset.catalog().nodes[0];
        if n > 4096
            || asset.catalog().source_triangles as usize != glb.indices.len() / 3
            || (center - root.center).len() > 0.01 * radius
            || (extent - root.extent).len() > 0.01 * radius
        {
            return Err("Supply a matching model, compact asset with at most 4096 nodes and its camera level".into());
        }
        let directory = HEADER_BYTES + n * NODE_BYTES;
        fs::create_dir(out)?;
        let mut info = BufWriter::new(fs::File::create(out.join("inputs.txt"))?);
        writeln!(info,"Original triangles {}\nOriginal vertices {}\nSmooth vertices {}\nPages {}\nDirectory bytes {}\nCompact file bytes {}\nCoarse triangles {}\nEye {:?}\nBounds center {:?}\nBounds radius {}\nFeatures {}",
            glb.indices.len()/3,glb.verts.len(),smooth.verts.len(),n,directory,asset.catalog().file_len,root.triangles,camera.encode(),center.array(),radius,schwartz::MODULES)?;
        info.flush()?;
        Ok(Self {
            glb,
            smooth,
            compact: compact.into(),
            center,
            radius,
            camera,
            out: out.into(),
            captures,
        })
    }
    fn poses(&self) -> Vec<Camera> {
        (0..FRAMES)
            .map(|i| {
                let phase = i as f32 * TAU / FRAMES as f32;
                let eye = self.center
                    + v(phase.sin(), 0.24 + 0.38 * (phase * 2.).sin(), phase.cos()).norm()
                        * self.radius
                        * (1.9 + 0.96 * (phase * 2.).sin());
                let aim = self.center + X * (0.62 * self.radius * (phase * 3.).sin());
                Camera::new(eye, aim, 48.)
            })
            .collect()
    }
    fn install(&self, e: &mut Engine, p: Profile) -> Result<(), String> {
        if let Some(b) = p.budget() {
            e.renderer.visibility.virtual_geometry.set_budget(b)?;
            e.mount_geometry(0, Asset::open(&self.compact)?)?;
        } else {
            e.renderer.visibility.custom(
                CUSTOM,
                if p == Profile::Original {
                    &self.glb
                } else {
                    &self.smooth
                },
            );
        }
        e.rewind_effects();
        Ok(())
    }
    fn bytes(&self, p: Profile, s: Stats) -> usize {
        let mesh = match p {
            Profile::Original => &self.glb,
            Profile::Smooth => &self.smooth,
            _ => return s.gpu_bytes as usize,
        };
        std::mem::size_of_val(mesh.verts.as_slice())
            + std::mem::size_of_val(mesh.indices.as_slice())
    }
}

fn warm(e: &mut Engine, cameras: &[Camera]) {
    for c in cameras {
        e.scene.camera = *c;
        e.draw();
        gl::sync();
    }
    assert_eq!(gl::check(), 0);
}
struct Measurement {
    wall: u64,
    submission: u64,
    triangles: u32,
    calls: u32,
    geometry: Stats,
}
fn timed(e: &mut Engine, cameras: &[Camera], p: Profile) -> Vec<Measurement> {
    let mut result = Vec::with_capacity(cameras.len());
    gl::sync();
    for cam in cameras {
        e.scene.camera = *cam;
        let start = Instant::now();
        e.draw();
        let submission = start.elapsed();
        gl::sync();
        let wall = start.elapsed();
        let geometry = e.renderer.visibility.virtual_geometry.stats();
        assert_eq!(gl::check(), 0);
        assert!(e.renderer.stats.main_triangles > 0);
        if let Some(b) = p.budget() {
            assert!(geometry.resident <= b.pages && geometry.gpu_bytes <= b.bytes);
            assert_eq!(geometry.faults, 0);
            assert_eq!(e.renderer.stats.main_triangles, geometry.drawn_triangles);
            if p == Profile::Leaves {
                assert_eq!(geometry.fallbacks, 0);
            }
        }
        result.push(Measurement {
            wall: wall.as_nanos() as u64,
            submission: submission.as_nanos() as u64,
            triangles: e.renderer.stats.main_triangles,
            calls: if p.budget().is_some() {
                geometry.draw_calls
            } else {
                1
            },
            geometry,
        });
    }
    result
}
fn study(e: &mut Engine, input: &Inputs) -> Result<(), Box<dyn std::error::Error>> {
    let mut f = BufWriter::new(fs::File::create(input.out.join("frames.csv"))?);
    writeln!(f,"round,order,path,profile,frame,wall_ns,submit_ns,triangles,geometry_draws,drawn_pages,resident_pages,mesh_bytes,uploads,bytes_read,evictions,fallbacks,limited,worst_error_px")?;
    let fixed = [input.camera; FRAMES];
    let orbit = input.poses();
    for round in 0..ROUNDS {
        let mut cases = CASES;
        if round % 2 == 1 {
            cases.reverse();
        }
        for (index, p) in cases.into_iter().enumerate() {
            input.install(e, p)?;
            warm(e, &fixed[..FIXED_WARMUP]);
            let current = e.renderer.visibility.virtual_geometry.stats();
            if p.budget().is_some() {
                assert_eq!(current.uploads, 0);
                assert_eq!(current.requested, 0);
                if p == Profile::Leaves {
                    assert_eq!(
                        current.drawn_triangles as usize,
                        input.glb.indices.len() / 3
                    );
                }
            }
            // Prewarm each path with its own complete traversal. The moving
            // profile includes all further streaming traffic during timing.
            for (name, poses) in [("fixed", &fixed[..]), ("orbit", &orbit[..])] {
                if name == "orbit" {
                    warm(e, poses);
                }
                let data = timed(e, poses, p);
                let mut wall: Vec<_> = data.iter().map(|r| r.wall).collect();
                wall.sort_unstable();
                println!(
                    "Round {} {} {} p50 {:0.3} ms, {}–{} triangles",
                    round + 1,
                    name,
                    p.name(),
                    wall[wall.len() / 2] as f64 / 1e6,
                    data.iter().map(|x| x.triangles).min().unwrap(),
                    data.iter().map(|x| x.triangles).max().unwrap()
                );
                for (i, r) in data.iter().enumerate() {
                    let s = r.geometry;
                    writeln!(
                        f,
                        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.4}",
                        round + 1,
                        index + 1,
                        name,
                        p.name(),
                        i,
                        r.wall,
                        r.submission,
                        r.triangles,
                        r.calls,
                        s.drawn_pages,
                        s.resident,
                        input.bytes(p, s),
                        s.uploads,
                        s.bytes_read,
                        s.evictions,
                        s.fallbacks,
                        s.limited,
                        s.worst_error_px
                    )?;
                }
                f.flush()?;
            }
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() < 4
        || args[4..]
            .iter()
            .any(|a| a != "--captures" && a != "--quality-only" && a != "--timing-only")
    {
        return Err("Usage: geometry-study ORIGINAL.glb COMPACT.scmesh PROXY.scw NEW_DIRECTORY [--captures] [--quality-only | --timing-only]".into());
    }
    let timing = args[4..].iter().all(|a| a != "--quality-only");
    let quality = args[4..].iter().all(|a| a != "--timing-only");
    if !timing && !quality {
        return Err("Select one workload or omit both selectors".into());
    }
    let input = Inputs::load(
        Path::new(&args[0]),
        Path::new(&args[1]),
        Path::new(&args[2]),
        Path::new(&args[3]),
        args[4..].iter().any(|a| a == "--captures"),
    )?;
    let _egl = window::Headless::new(W as i32, H as i32)?;
    gl::init(W as i32, H as i32);
    let mut level = Level::new(VOID, 0);
    let mut actor = Actor::new(CUSTOM, ZERO);
    actor.body = GHOST;
    actor.mat.color = ONE;
    actor.mat.rough = 0.63;
    level.scene.spawn(actor)?;
    level.scene.camera = input.camera;
    let mut e = level.into_engine();
    e.options.width = W as u32;
    e.options.height = H as u32;
    e.options.quality = 2;
    e.options.taa = false;
    if timing {
        study(&mut e, &input)?;
    }
    if quality {
        quality::study(&mut e, &input)?;
    }
    Ok(())
}
