//! An original railway terminus built in metres. Only the finished SCWORLD
//! archive is shipped to the browser. All transport here is ordinary geometry.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh},
    scene::{field::*, kind::POINT, Actor, Camera, Surface, GHOST},
    terrain::VOID,
};
mod passengers;
mod station;
mod track;
mod train;

const STEEL: Finish = Finish(v(0.45, 0.5, 0.53), 2.);
const TRIM: Finish = Finish(v(0.81, 0.8, 0.69), 2.);
const DARK: Finish = Finish(v(0.105, 0.135, 0.16), 1.);
const INK: Finish = Finish(v(0.042, 0.056, 0.067), 5.);
const TILE: Finish = Finish(v(0.36, 0.43, 0.48), 1.);
const BRASS: Finish = Finish(v(0.92, 0.56, 0.27), 2.);
const GOLD: Finish = Finish(v(1., 0.51, 0.115), 3.);
const WHITE: Finish = Finish(v(0.73, 0.90, 1.), 3.);
const CREAM: Finish = Finish(v(1., 0.83, 0.56), 3.);
const RED: Finish = Finish(v(1., 0.13, 0.027), 3.);
fn scale(f: Finish, x: f32) -> Finish {
    Finish(f.0 * x, f.1)
}

// A cast rim has a front face, a recess, and an independently lit back.
// The bevel is a second, slightly larger rim on the fixture.
#[allow(clippy::too_many_arguments)]
fn arch(
    m: &mut Mesh,
    origin: V3,
    rx: f32,
    ry: f32,
    width: f32,
    depth: f32,
    from: f32,
    to: f32,
    n: usize,
    f: Finish,
) {
    for k in 0..n {
        let at = |i: usize, d: f32| {
            let (sin, cos) = mix(from, to, i as f32 / n as f32).sin_cos();
            origin + v((rx - d) * cos, (ry - d) * sin, 0.)
        };
        let [a, b, c, d] = [at(k, 0.), at(k + 1, 0.), at(k + 1, width), at(k, width)];
        let z = Z * (0.5 * depth);
        m.panel([a + z, b + z, c + z, d + z], f);
        m.panel([a - z, d - z, c - z, b - z], f);
        m.panel([a - z, b - z, b + z, a + z], f);
        m.panel([d + z, c + z, c - z, d - z], f);
    }
}
fn wheel(m: &mut Mesh, c: V3, r: f32, w: f32, z: f32, f: Finish) {
    arch(m, c, r, r, w, z, 0., TAU, if r < 0.3 { 28 } else { 128 }, f);
}
fn stroke(m: &mut Mesh, a: V3, b: V3, w: f32, z: f32, f: Finish) {
    let delta = b - a;
    m.block(
        (a + b) * 0.5,
        v(delta.len() + w * 0.25, w, z),
        Quat::axis(Z, delta.y.atan2(delta.x)),
        f,
    );
}
// Each pair of digits specifies x and y on a 5 × 8 grid. Spaces lift the
// pen, so the resulting metal or glass lettering has real stroke depth.
fn label(m: &mut Mesh, origin: V3, text: &str, h: f32, f: Finish) {
    for (i, c) in text.chars().enumerate() {
        let offset = i as f32 * 7. - (text.chars().count() as f32 * 7. - 2.) * 0.5;
        let p = |x: f32, y: f32| origin + v(offset + x, y - 4., 0.) * (h * 0.125);
        let mut line = |a, b| stroke(m, a, b, h * 0.112, h * 0.044, f);
        let glyph = match c {
            '0' => "104051574818070110",
            '1' => "072820 0040",
            '2' => "071848575641010050",
            '3' => "084857554414 4453514000",
            '4' => "040628 0454 4840",
            '5' => "580804445351401001",
            '6' => "584818070110405153441404",
            '7' => "085810",
            '8' => "144453514010011314055548180715",
            '9' => "001040515748180705144454",
            'A' => "000718485750 0353",
            'B' => "00084857554404 4453514000",
            'C' => "5748180701104051",
            'D' => "00083857513000",
            'E' => "58080050 0444",
            'F' => "000858 0444",
            'G' => "57481807011040515333",
            'H' => "0008 0454 5058",
            'I' => "0848 2820 0040",
            'K' => "0008 580454 2450",
            'L' => "080050",
            'M' => "0008245850",
            'N' => "00085058",
            'O' => "104051574818070110",
            'P' => "00084857554404",
            'R' => "00084857554404 2450",
            'S' => "584818070514445351401000",
            'T' => "0858 2820",
            'U' => "080110405158",
            'V' => "083058",
            'X' => "0850 0058",
            'Y' => "082458 2420",
            'Z' => "08580050",
            '>' => "042454 275421",
            _ => "",
        };
        for part in glyph.split_whitespace() {
            let mut last = None;
            for digit in part.as_bytes().chunks_exact(2) {
                let next = p((digit[0] - b'0') as f32, (digit[1] - b'0') as f32);
                if let Some(old) = last {
                    line(old, next);
                }
                last = Some(next);
            }
        }
    }
}

fn batch(
    level: &mut Level,
    m: Mesh,
    positions: &[V3],
    rough: f32,
    metal: f32,
    glow: f32,
) -> Result<(), String> {
    let kind = level.register(m)?;
    for &pos in positions {
        let mut a = Actor::new(kind, pos);
        a.body = GHOST;
        // A bay has many lamp faces and an arbitrary model origin.
        // Its physical emitters are separate, explicitly positioned lights.
        a.range = 0.05;
        a.mat = Surface {
            color: ONE,
            rough,
            metal,
            glow,
            texture: -1,
        };
        level.scene.spawn(a)?;
    }
    Ok(())
}
fn lit(level: &mut Level, m: Mesh, positions: &[V3]) -> Result<(), String> {
    batch(level, m, positions, 0.38, 0.35, 7.6)
}
fn point(level: &mut Level, at: V3, rgb: V3, power: f32, radius: f32) -> Result<(), String> {
    let mut a = Actor::new(POINT, at);
    a.mat.color = rgb;
    a.mat.glow = power;
    a.range = radius;
    level.scene.spawn(a)?;
    Ok(())
}
fn panel(
    level: &mut Level,
    at: V3,
    rot: V3,
    size: [f32; 2],
    rgb: V3,
    power: f32,
    radius: f32,
) -> Result<(), String> {
    let mut a = Actor::new(POINT, at);
    a.mat.color = rgb;
    a.mat.glow = power;
    a.range = radius;
    a.rot = rot;
    a.flags = schwartz::scene::RECT_LIGHT;
    a.size = v(size[0], size[1], 0.01);
    level.scene.spawn(a)?;
    Ok(())
}
fn build() -> Result<Level, String> {
    let mut l = Level::new(VOID, 711);
    l.scene.camera = Camera::new(v(-0.79, 1.16, 4.15), v(0.51, 1.06, -14.5), 41.5);
    for (k, v) in [
        (SUN_POWER, 0.),
        (SUN_AZ, 18.),
        (SUN_EL, -5.75),
        (AMBIENT, 0.16),
        (FOG, 0.054),
        (FOG_HEIGHT, 28.),
        (HAZE, 0.79),
        (EXPOSURE, -0.14),
        (CONTRAST, 1.04),
        (SATURATION, 0.98),
        (BLOOM, 0.315),
        (VIGNETTE, 0.28),
        (SHARPEN, 0.21),
        (AO, 1.87),
        (BOUNCE, 0.78),
        (CLOUDS, 0.),
        (WATER_ON, 0.),
        (MIST, 1.07),
        (WIND, 0.),
        (SHAFTS, 0.),
    ] {
        l.scene.settings[k] = v;
    }
    station::build(&mut l)?;
    train::build(&mut l)?;
    passengers::build(&mut l)?;
    Ok(l)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .ok_or("Pass an .scw destination")?;
    let l = build()?;
    let bytes = l.encode()?;
    println!(
        "{} actors, {} models, {} unique vertices, {} bytes",
        l.scene.actors.len(),
        l.meshes.len(),
        l.meshes.iter().map(|m| m.verts.len()).sum::<usize>(),
        bytes.len()
    );
    std::fs::write(output, bytes)?;
    Ok(())
}
