//! Original industrial alley for the paired material streaming test.
//! cargo run --release --example material_tiles --features levels,material_tiles -- /tmp/tiles
use schwartz::{
    level::Level,
    math::{v, ONE, V3},
    mesh::{Mesh, BASE},
    scene::{field, finish, kind, Actor, Camera, Surface, GHOST},
    terrain::VOID,
    texture_stream::{cook_materials, cook_with, Material, Options},
};
use std::path::Path;
const N: usize = 512;
type Rgb = [u8; 3];
struct Maps {
    color: Vec<u8>,
    normal: Vec<u8>,
    mask: Vec<u8>,
    emissive: Vec<u8>,
}
fn noise(x: usize, y: usize) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x24f32019) ^ (y as u32).wrapping_mul(0x7842eba7);
    n = (n ^ (n >> 15)).wrapping_mul(0x82a1db43);
    (n ^ (n >> 13)) as f32 / u32::MAX as f32
}
fn cloud(x: usize, y: usize, scale: usize) -> f32 {
    let fade = |v: usize| {
        let f = (v % scale) as f32 / scale as f32;
        f * f * (3. - 2. * f)
    };
    let fx = fade(x);
    let fy = fade(y);
    let a = x / scale;
    let b = y / scale;
    let line = |row| noise(a, row) * (1. - fx) + noise(a + 1, row) * fx;
    line(b) * (1. - fy) + line(b + 1) * fy
}
fn paint(rgb: Rgb, d: f32) -> Rgb {
    rgb.map(|c| (c as f32 * d) as u8)
}
fn letters(x: usize, y: usize, offset: [usize; 2], pitch: [usize; 2], text: &str) -> bool {
    let Some(x) = x.checked_sub(offset[0]) else {
        return false;
    };
    let Some(y) = y.checked_sub(offset[1]) else {
        return false;
    };
    let col = x / pitch[0];
    let row = y / pitch[1];
    if row > 6 || col % 6 == 5 {
        return false;
    }
    let bits = match text.as_bytes().get(col / 6) {
        Some(b'S') => [31, 16, 16, 31, 1, 1, 31],
        Some(b'E') => [31, 16, 16, 30, 16, 16, 31],
        Some(b'C') => [15, 16, 16, 16, 16, 16, 15],
        Some(b'T') => [31, 4, 4, 4, 4, 4, 4],
        Some(b'O') => [14, 17, 17, 17, 17, 17, 14],
        Some(b'R') => [30, 17, 17, 30, 20, 18, 17],
        Some(b'0') => [14, 17, 19, 21, 25, 17, 14],
        Some(b'7') => [31, 1, 1, 2, 4, 8, 8],
        Some(b'A') => [14, 17, 17, 31, 17, 17, 17],
        Some(b'D') => [30, 17, 17, 17, 17, 17, 30],
        Some(b'K') => [17, 18, 20, 24, 20, 18, 17],
        _ => return false,
    };
    bits[row] & (16 >> (col % 6)) != 0
}
// RGB, height, occlusion/roughness/metal, emission colour and strength.
fn sample(id: usize, x: usize, y: usize) -> (Rgb, f32, Rgb, Rgb, u8) {
    let grain = noise(x, y);
    let pits = cloud(x, y, 5);
    let stain = cloud(x, y, 34);
    let m = cloud(x, y, 13);
    let shade = 0.61 + 0.29 * grain + 0.33 * stain + 0.16 * m;
    let off = [0; 3];
    if id == 0 {
        let y = N - 1 - y;
        let edge = x.min(N - 1 - x).min(y / 2).min((N - 1 - y) / 2);
        let led = if (x % 4 == 0) || (y % 7 == 0) {
            105
        } else {
            246
        };
        if letters(x, y, [45, 160], [7, 26], "SECTOR") {
            return ([182, 235, 240], 0.3, [255, 87, 20], [107, 235, 255], led);
        }
        if letters(x, y, [340, 92], [11, 47], "07") {
            return ([255, 173, 54], 0.4, [255, 56, 20], [255, 120, 18], led);
        }
        let striped = (x + y / 2) % 21 < 10;
        if x > 40 && x < 295 && ((95..111).contains(&y) || (394..410).contains(&y) && striped) {
            return ([226, 161, 42], 0.14, [233, 107, 48], [255, 163, 10], 106);
        }
        if (314..318).contains(&x) && (83..433).contains(&y) {
            return ([96, 197, 222], 0.2, [240, 46, 90], [52, 183, 244], 170);
        }
        if (4..7).contains(&edge) {
            return ([52, 166, 200], 0.1, [255, 50, 154], [32, 211, 235], 180);
        }
        if edge < 12 {
            return (
                paint([65, 80, 89], shade),
                edge as f32 / 8.,
                [145, 68, 212],
                off,
                0,
            );
        }
        let cut = if x % 8 == 0 || y % 16 == 0 { 0.64 } else { 1. };
        (
            paint([26, 38, 53], shade * cut),
            grain * 0.025,
            [252, 49, 121],
            off,
            0,
        )
    } else if id == 1 {
        let course = y / 32;
        let x = x + 32 * (course % 2);
        let dx = (x % 64).min(63 - x % 64);
        let dy = (y % 32).min(31 - y % 32);
        let edge = dx.min(dy) as f32 + 1.6 * (pits - 0.5);
        let wet = cloud(x, y / 6, 23);
        let chip = (grain - 0.84).max(0.) * 4.3;
        let shade = shade * (0.6 + 0.4 * wet) * (1. - 0.51 * chip);
        let coarse = noise(x / 64, course);
        let high = (edge * 0.42 - 0.24).clamp(0., 1.);
        let mortar = paint([95, 101, 104], shade);
        let stone = paint([147, 115, 98], shade * (0.74 + 0.36 * coarse));
        let color = std::array::from_fn(|i| {
            (mortar[i] as f32 * (1. - high) + stone[i] as f32 * high) as u8
        });
        let h = high * (1.9 + coarse * 0.8) + 0.4 * grain + 0.43 * pits - 0.4 * chip;
        (
            color,
            h,
            [(127. + 128. * high) as u8, (117. + 122. * wet) as u8, 0],
            off,
            0,
        )
    } else {
        let slick = (stain * 1.05 + 0.25 * pits + 0.22 * m - 0.68)
            .mul_add(7., 0.4)
            .clamp(0., 1.);
        let paint_mark = ((236..242).contains(&y)
            || (247..261).contains(&y)
            || (280..310).contains(&y) && (x + y) % 58 < 26
            || letters(x, N - 1 - y, [172, 245], [6, 9], "DOCK 07"))
            && grain + 0.55 * m > 0.38;
        let color = if paint_mark {
            [249, 169, 41]
        } else {
            [64, 73, 83]
        };
        let shade = (shade + 0.37 * (grain - 0.5) + 0.23 * (pits - 0.5)) * (1. - 0.31 * slick);
        let h = (0.6 * grain + 0.22 * pits + 0.16 * m) * (1. - slick * 0.96)
            + 0.03 * stain
            + if paint_mark { 0.06 } else { 0. };
        (
            paint(color, shade),
            h,
            [243, (162. - 149. * slick) as u8, 9],
            off,
            0,
        )
    }
}
fn maps(id: usize) -> Maps {
    let mut out = Maps {
        color: vec![],
        normal: vec![],
        mask: vec![],
        emissive: vec![],
    };
    let mut height = vec![0.; N * N];
    for y in 0..N {
        for x in 0..N {
            let (rgb, h, orm, emit, power) = sample(id, x, y);
            height[y * N + x] = h;
            out.color.extend(rgb);
            out.color.push(255);
            out.mask.extend(orm);
            out.mask.push(255);
            out.emissive.extend(emit);
            out.emissive.push(power);
        }
    }
    for y in 0..N {
        for x in 0..N {
            let dx = height[y * N + x.saturating_sub(1)] - height[y * N + (x + 1).min(N - 1)];
            let dy = height[y.saturating_sub(1) * N + x] - height[(y + 1).min(N - 1) * N + x];
            let n = v(dx, dy, 1.8).norm();
            out.normal
                .extend([n.x, n.y, n.z].map(|c| (128. + 127. * c) as u8));
            out.normal.push(255);
        }
    }
    out
}
fn scene(after: bool) -> Result<Vec<u8>, String> {
    let mut level = Level::new(VOID, 42);
    let s = &mut level.scene.settings;
    for (field, val) in [
        (field::AMBIENT, 0.61),
        (field::SUN_POWER, 1.35),
        (field::SUN_AZ, 122.),
        (field::SUN_EL, 34.),
        (field::FOG, 0.),
        (field::BLOOM, 0.30),
        (field::EXPOSURE, -0.18),
        (field::SATURATION, 1.04),
        (field::WATER_ON, 0.),
    ] {
        s[field] = val;
    }
    level.scene.camera = Camera::new(v(-1.9, 1.65, 4.2), v(-0.2, 1.6, 0.3), 49.);
    for (id, pos, w, h) in [
        (0, v(-1.35, 1.88, 0.16), 2.65, 1.05),
        (1, v(0., 2.55, 0.), 10., 5.1),
        (2, v(0., 0., 4.7), 10., 9.4),
    ] {
        let mut mesh = Mesh::default();
        let p = |x: f32, y: f32| {
            if id == 2 {
                v(x * w, 0., -y * h)
            } else {
                v(x * w, y * h, 0.)
            }
        };
        mesh.panel(
            [p(-0.5, -0.5), p(0.5, -0.5), p(0.5, 0.5), p(-0.5, 0.5)],
            BASE,
        );
        if !after {
            for vertex in &mut mesh.verts {
                vertex.uv = [
                    (vertex.uv[0] + (id % 2) as f32) * 0.5,
                    (vertex.uv[1] + (id / 2) as f32) * 0.5,
                ];
            }
        }
        let mut a = Actor::new(level.register(mesh)?, pos);
        a.body = GHOST;
        a.mat = Surface {
            color: ONE,
            texture: finish::streamed(if after { id } else { 0 }).unwrap(),
            rough: [0.39, 0.71, 0.50][id as usize],
            ..Surface::default()
        };
        level.scene.spawn(a)?;
    }
    let steel = v(0.24, 0.28, 0.32);
    let cyan = v(0.18, 0.76, 1.);
    let amber = v(1., 0.48, 0.1);
    let mut part = |kind, pos: V3, size: V3, color: V3, glow: f32, rot: V3| -> Result<(), String> {
        let mut a = Actor::new(kind, pos);
        a.size = size;
        a.rot = rot;
        a.body = GHOST;
        a.mat = Surface {
            color,
            rough: 0.31,
            metal: 0.71,
            glow,
            ..Surface::default()
        };
        level.scene.spawn(a)?;
        Ok(())
    };
    let zero = v(0., 0., 0.);
    part(
        kind::BOX,
        v(-1.35, 1.88, 0.075),
        v(2.77, 1.17, 0.15),
        steel,
        0.,
        zero,
    )?;
    for x in [-2.7, -0.01] {
        for y in [1.341, 2.42] {
            part(
                kind::CYLINDER,
                v(x, y, 0.155),
                v(0.043, 0.045, 0.043),
                v(0.72, 0.79, 0.83),
                0.,
                v(90., 0., 0.),
            )?;
        }
    }
    for (x, r) in [
        (-3.2, 0.14),
        (-3.0, 0.08),
        (0.44, 0.11),
        (0.605, 0.08),
        (2.62, 0.17),
    ] {
        part(
            kind::CYLINDER,
            v(x, 2.55, 0.09),
            v(r, 5.1, r),
            steel,
            0.,
            zero,
        )?;
        for y in [0.26, 0.37, 1.55, 2.65, 2.76, 3.8] {
            part(
                kind::CYLINDER,
                v(x, y, 0.09),
                v(r + 0.035, 0.062, r + 0.035),
                v(0.46, 0.5, 0.51),
                0.,
                zero,
            )?;
        }
    }
    for x in [-4., -2., 0., 2., 4.] {
        part(
            kind::BOX,
            v(x, 0.11, 0.15),
            v(1.988, 0.22, 0.32),
            v(0.32, 0.31, 0.32),
            0.,
            zero,
        )?;
        part(
            kind::BOX,
            v(x, 0.195, 0.314),
            v(1.95, 0.025, 0.012),
            steel,
            0.,
            zero,
        )?;
    }
    for (x, color) in [(-1.35, cyan), (1.72, amber)] {
        part(
            kind::BOX,
            v(x, 2.91, 0.14),
            v(1.32, 0.11, 0.25),
            steel,
            0.,
            zero,
        )?;
        part(
            kind::BOX,
            v(x, 2.855, 0.22),
            v(1.22, 0.033, 0.08),
            color,
            6.,
            zero,
        )?;
    }
    for (pos, color, glow, range) in [
        (v(-1.4, 2.52, 0.68), cyan, 5., 3.7),
        (v(1.82, 2.62, 0.43), amber, 9., 3.6),
        (v(0.48, 0.42, 0.48), cyan, 2.1, 2.5),
    ] {
        let mut lamp = Actor::new(kind::POINT, pos);
        lamp.mat.color = color;
        lamp.mat.glow = glow;
        lamp.range = range;
        level.scene.spawn(lamp)?;
    }
    level.encode()
}
fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("Pass a directory for the two archives")?;
    let dir = Path::new(&path);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let write =
        |name: &str, data: Vec<u8>| std::fs::write(dir.join(name), data).map_err(|e| e.to_string());
    let materials = [0, 1, 2].map(maps);
    let mut sheet = vec![0; 4 * N * N * 4];
    for (id, m) in materials.iter().enumerate() {
        for (y, row) in m.color.chunks_exact(N * 4).enumerate() {
            let start = ((id / 2 * N + y) * 2 * N + id % 2 * N) * 4;
            sheet[start..start + N * 4].copy_from_slice(row);
        }
    }
    let inputs = materials.each_ref().map(|m| Material {
        color: &m.color,
        normal: &m.normal,
        mask: &m.mask,
        emissive: &m.emissive,
    });
    write(
        "before.sctex",
        cook_with(
            1024,
            1024,
            &sheet,
            Options {
                repeat: false,
                srgb: true,
            },
        )?,
    )?;
    write("after.sctex", cook_materials(N as u32, &inputs)?)?;
    write("before.scw", scene(false)?)?;
    write("after.scw", scene(true)?)
}
