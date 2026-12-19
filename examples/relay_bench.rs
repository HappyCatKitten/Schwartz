//! Replay captured triangles through Schwartz's native driver. This isolates
//! rasterization and shading from scene updates, visibility and presentation.
#[allow(dead_code)]
#[path = "../native/window.rs"]
mod window;
use schwartz::gpu::{
    self,
    host::{self, replay::Replay},
};
use std::{io::Read, time::Instant};

const VERTEX: &str = r#"
layout(location=0) in vec4 clip;
layout(location=1) in vec4 worldRoughness;
layout(location=2) in vec4 normalMetallic;
layout(location=3) in vec4 baseEmission;
out vec4 posRough;
out vec4 normMetal;
out vec4 baseGlow;
void main(){
    gl_Position=vec4(clip.x,-clip.y,clip.zw);
    posRough=worldRoughness;
    normMetal=normalMetallic;
    baseGlow=baseEmission;
}
"#;

const FRAGMENT: &str = concat!(
    r#"
in vec4 posRough;
in vec4 normMetal;
in vec4 baseGlow;
out vec4 color;
"#,
    include_str!("relay/shade.glsl"),
    r#"
void main(){color=shade(posRough,normMetal,baseGlow);}
"#
);

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const TARGET: u32 = 29;
const PROG: u32 = 14;

fn mesh(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if bytes.len() < 16
        || &bytes[..4] != b"SCM1"
        || bytes[12..16] != [0; 4]
        || cfg!(target_endian = "big")
    {
        return Err("Expected SCM1 mesh on a little-endian host".to_string());
    }
    let nv = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as u64;
    let ni = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as u64;
    if nv == 0 || ni == 0 || !ni.is_multiple_of(3) || 16 + nv * 64 + ni * 4 != bytes.len() as u64 {
        return Err("Mesh length mismatch".to_owned());
    }
    Ok(bytes[16..].split_at(nv as usize * 64))
}

fn main() -> Result<(), String> {
    let mut sweeps = 9;
    let mut path = None;
    let mut source = None;
    let mut audit = false;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        if key == "--audit" {
            audit = true;
            continue;
        }
        let value = args.next().ok_or("Missing flag value")?;
        match key.as_str() {
            "--out" => path = Some(value),
            "--mesh" => source = Some(value),
            "--sweeps" => sweeps = value.parse::<u32>().map_err(|_| "Expected sweep count")?,
            _ => return Err("Use --mesh scene.bin --out file.rgba --sweeps 9 [--audit]".into()),
        }
    }
    if !(1..=100).contains(&sweeps) {
        return Err("Use 1 to 100 sweeps".into());
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(source.ok_or("Specify --mesh")?).map_err(|e| e.to_string())?;
    file.take((1 << 30) + 17)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > (1 << 30) + 16 {
        return Err("Mesh exceeds 1 GiB".to_owned());
    }
    let (vertices, indices) = mesh(&bytes)?;
    println!(
        "vertices {}\nindices {}\ntriangles {}",
        vertices.len() / 64,
        indices.len() / 4,
        indices.len() / 12
    );
    let _display = window::Headless::new(WIDTH as i32, HEIGHT as i32)?;
    host::init_device(WIDTH as i32, HEIGHT as i32);
    gpu::program(PROG, VERTEX, FRAGMENT);
    gpu::target(TARGET, WIDTH, HEIGHT, gpu::COLOR8);
    let replay = Replay::new(PROG, TARGET, vertices, indices)?;
    let sweep = |frames| {
        for _ in 0..frames {
            replay.draw();
        }
        host::sync();
    };
    sweep(20);
    for _ in 0..sweeps {
        let start = Instant::now();
        sweep(36);
        println!("sweep_ms {:.6}", start.elapsed().as_secs_f64() * 1000.);
    }
    if audit {
        println!("passing_samples {}", replay.passing_samples());
    }
    let (_, _, pixels) = host::read_target(TARGET);
    let error = host::check();
    if error != 0 {
        return Err(format!("OpenGL error {error:#x}"));
    }
    if let Some(path) = path {
        std::fs::write(path, pixels).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_corrupt_streams() {
        for n in 0..32 {
            assert!(mesh(&vec![0; n]).is_err());
        }
        let mut data = b"SCM1".to_vec();
        for n in [3u32, 3, 0] {
            data.extend(n.to_le_bytes());
        }
        data.resize(16 + 192 + 12, 0);
        assert!(mesh(&data).is_ok());
        data[4] = 0xff;
        assert!(mesh(&data).is_err());
    }
}
