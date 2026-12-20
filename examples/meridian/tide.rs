//! An offshore tide clock. The engraved dial, polished brass bezel and
//! city blocks are three independent range sources competing for admission.
use super::*;
use schwartz::{cluster, texture_stream};
use std::path::Path;

fn bezel(proxy: bool) -> Mesh {
    let mut m = Mesh::default();
    let (steps, sides) = if proxy { (32, 6) } else { (192, 16) };
    for (r, z, thickness, f) in [
        (5.62, 0.02, 0.48, ENAMEL),
        (5.84, 0.33, 0.18, GOLD),
        (5.22, 0.28, 0.15, BRONZE),
        (5.12, 0.37, 0.052, SUN),
    ] {
        m.torus(Z * z, r, thickness, steps, sides, f);
    }
    m
}

fn pier() -> Mesh {
    let mut m = Mesh::default();
    m.rod(-Z * 0.68, -Z * 0.04, 5.75, 96, DARK);
    let at = |i: f32| {
        let a = i * TAU / 60.;
        v(a.sin(), a.cos(), 0.)
    };
    for i in 0..60 {
        let spoke = at(i as f32);
        let major = i % 5 == 0;
        let f = if major { LAMP } else { GOLD };
        m.rod(
            spoke * 5.58 + Z * 0.4,
            spoke * 5.58 + Z * 0.54,
            if major { 0.11 } else { 0.046 },
            8,
            f,
        );
        if major {
            let outer = spoke * 6.02;
            m.rod(outer - Z * 0.28, outer + Z * 0.28, 0.22, 8, BRONZE);
            m.rod(outer + Z * 0.28, outer + Z * 0.32, 0.12, 6, GOLD);
        }
    }
    for (a, l, w, z, f) in [
        (52., 2.83, 0.28, 0.18, GOLD),
        (9., 4.47, 0.17, 0.29, CREAM),
        (36., 4.76, 0.073, 0.38, PEACH),
    ] {
        let p = at(a);
        beam(&mut m, -p * 0.81 + Z * z, p * l + Z * z, w, 0.052, f);
    }
    m.rod(Z * 0.10, Z * 0.50, 0.36, 20, BRONZE);
    m.rod(Z * 0.50, Z * 0.53, 0.22, 20, LAMP);
    for (y, r, top, f) in [
        (-10., 4.4, -7.41, DARK),
        (-7.41, 4.52, -7.2, GOLD),
        (-7.2, 4.2, -6.75, ENAMEL),
        (-6.75, 4.23, -6.62, LAMP),
        (-6.62, 4., -6.46, BRONZE),
    ] {
        m.rod(Y * y, Y * top, r, 48, f);
    }
    for s in [-1., 1.] {
        for z in [-0.81, 0.74] {
            m.rod(
                v(s * 2.15, -6.51, z),
                v(s * 1.94, -5.27, z * 0.24),
                0.29,
                8,
                GOLD,
            );
        }
        m.rod(
            v(s * 3.3, -6.53, 0.),
            v(s * 4.85, -3.02, 0.),
            0.18,
            8,
            BRONZE,
        );
    }
    m
}

fn dial() -> Mesh {
    let mut m = Mesh::default();
    let point = |m: &mut Mesh, x, y| {
        m.vertex(
            v(x * 5.44, y * 5.44, 0.),
            Z,
            [(x + 1.) * 0.5, (y + 1.) * 0.5],
            Finish(ONE, 0.),
        )
    };
    let center = point(&mut m, 0., 0.);
    for i in 0..96 {
        let a = i as f32 * TAU / 96.;
        point(&mut m, a.cos(), a.sin());
        m.tri(center, 1 + i, 1 + (i + 1) % 96);
    }
    m
}

fn enamel() -> Result<Vec<u8>, String> {
    const SIZE: u32 = 1024;
    let mut plate = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for j in 0..SIZE {
        for i in 0..SIZE {
            let uv = |x: u32| (x as f32 + 0.5) * 2. / SIZE as f32 - 1.;
            let (x, y) = (uv(i), uv(j));
            let r = x.hypot(y);
            let a = x.atan2(y) / TAU;
            let tick =
                |count: f32, w: f32| ((a * count).round() - a * count).abs() * TAU / count * r < w;
            let star = (a * 8.).round() - a * 8.;
            let reach = if (a * 8.).round() as i32 % 2 == 0 {
                0.73
            } else {
                0.54
            };
            let gold = [234, 166, 68];
            let line = [255, 238, 178];
            let mut color = if y < 0. {
                if (y * 35. + (x * 13.).sin() * 0.4).fract().abs() < 0.12 {
                    [40, 119, 123]
                } else {
                    [19, 63, 75]
                }
            } else {
                [15, 48, 59]
            };
            if r > 0.72 {
                color = [4, 23, 29];
            }
            if tick(72., 0.0016) && (0.25..0.69).contains(&r) {
                color = [135, 113, 74];
            }
            if r < 0.15 + (reach - 0.15) * (1. - star.abs() * 3.8).max(0.) {
                color = if star < 0. { gold } else { line };
            }
            if [0.19, 0.25, 0.39, 0.69, 0.73, 0.87, 0.91]
                .iter()
                .any(|k| (r - *k).abs() < 0.003)
                || (r > 0.79 && tick(60., 0.005))
            {
                color = gold;
            }
            if r > 0.73 && tick(12., 0.021) || r > 0.85 && tick(240., 0.003) {
                color = line;
            }
            let wear = rand(i as i32, j as i32, 7) % 11;
            for c in color {
                plate.push((c + wear as u16).min(255) as u8);
            }
            plate.push(255);
        }
    }
    texture_stream::cook(SIZE, SIZE, &plate)
}

pub(super) fn write(dir: &Path) -> Result<(), String> {
    let (mut level, cells) = build()?;
    let pos = v(-9., 8.15, 116.);
    let proxy = bezel(true);
    let pages = cluster::build_graph_with_proxy(
        &bezel(false),
        cluster::BuildOptions::default(),
        &proxy,
        0.1,
    )
    .map_err(|e| e.to_string())?;
    let slot = level.meshes.len();
    let kind = level.register(proxy)?;
    level.scene.spawn(item(kind, pos, ONE, 0., ONE, 1.35))?;
    let kind = level.register(pier())?;
    level.scene.spawn(item(kind, pos, ONE, 0., ONE, 1.25))?;
    let kind = level.register(dial())?;
    let mut face = item(kind, pos, ONE, 0., ONE, 0.);
    face.mat.texture = finish::STREAMED;
    level.scene.spawn(face)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let save =
        |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).map_err(|e| e.to_string());
    save("city.scw", &level.encode()?)?;
    save("city.scpart", &cook_with_level(PITCH, &cells, &level)?)?;
    save("bezel.scmesh", &pages)?;
    save("dial.sctex", &enamel()?)?;
    save("slot.txt", slot.to_string().as_bytes())
}
