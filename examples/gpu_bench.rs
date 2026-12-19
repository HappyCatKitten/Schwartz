//! Matched workload for the Schwartz OpenGL driver and Unreal's Vulkan RHI.
//! Use the engine GPU API, omitting all world and material passes. Verification
//! happens after the timed sweeps. Neither engine presents to a window.
#[allow(dead_code)]
#[path = "../native/window.rs"]
mod window;
use schwartz::gpu::{self, host};
use std::time::Instant;

const VERTEX: &str = r#"
flat out uvec3 code;
void main(){
    const vec2 corner[6]=vec2[6](vec2(0,0),vec2(1,0),vec2(1,1),vec2(1,1),vec2(0,1),vec2(0,0));
    uint index=uint(gl_InstanceID)+uint(gl_VertexID)/6u;
    uint x=index%160u,y=index/160u;
    vec2 p=vec2(x,y)*8.0+corner[gl_VertexID%6]*7.0;
    gl_Position=vec4(p/vec2(640.0,360.0)-1.0,0.0,1.0);
    code=(x*uvec3(13,3,5)+y*uvec3(7,11,5)+uvec3(17,23,47)) & uvec3(255);
}
"#;
const FRAGMENT: &str = r#"
flat in uvec3 code;
out vec4 color;
void main() { color=vec4(vec3(code)/255.0,1.0); }
"#;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const INSTANCES: u32 = 160 * 90;
const TARGET: u32 = 29;
const PROG: u32 = 14;

fn pixel(x: u32, y: u32) -> [u8; 4] {
    if x % 8 == 7 || y % 8 == 7 {
        return [0, 0, 0, 255];
    }
    let (a, b) = (x / 8, y / 8);
    [
        (13 * a + 7 * b + 17) as u8,
        (3 * a + 11 * b + 23) as u8,
        (5 * a + 5 * b + 47) as u8,
        255,
    ]
}

fn main() -> Result<(), String> {
    let mut draws = 1u32;
    let mut sweeps = 9u32;
    let mut path = None;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        let value = args.next().ok_or("Missing flag value")?;
        match key.as_str() {
            "--out" => path = Some(value),
            "--sweeps" => sweeps = value.parse().map_err(|_| "Expected integer sweep count")?,
            "--draws" => draws = value.parse().map_err(|_| "Expected integer draw count")?,
            _ => return Err("Use --out file.rgba --sweeps 9 --draws 1".into()),
        }
    }
    if draws == 0 || !INSTANCES.is_multiple_of(draws) || !(1..=1000).contains(&sweeps) {
        return Err("The number of draws must divide 14,400. Use 1 to 1000 sweeps.".into());
    }
    let _display = window::Headless::new(WIDTH as i32, HEIGHT as i32)?;
    host::init_device(WIDTH as i32, HEIGHT as i32);
    gpu::program(PROG, VERTEX, FRAGMENT);
    gpu::target(TARGET, WIDTH, HEIGHT, gpu::COLOR8);
    let sweep = |frames| {
        for _ in 0..frames {
            gpu::procedural(PROG, TARGET, 6, INSTANCES, draws);
        }
        host::sync();
    };
    sweep(30);
    let mut timings = Vec::with_capacity(sweeps as usize);
    for _ in 0..sweeps {
        let start = Instant::now();
        sweep(120);
        timings.push(start.elapsed().as_secs_f64() * 1000.);
    }
    let (_, _, pixels) = host::read_target(TARGET);
    let error = host::check();
    if error != 0 {
        return Err(format!("OpenGL error {error:#x}"));
    }
    for (i, color) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let x = i as u32 % WIDTH;
        let y = i as u32 / WIDTH;
        let expected = pixel(x, y);
        if *color != expected {
            return Err(format!(
                "Pixel ({x}, {y}) expected {expected:?}, found {color:?}"
            ));
        }
    }
    if let Some(path) = path {
        std::fs::write(path, pixels).map_err(|e| e.to_string())?;
    }
    println!("verified {} pixels; draws {draws}", WIDTH * HEIGHT);
    for ms in timings {
        println!("sweep_ms {ms:.6}");
    }
    Ok(())
}
