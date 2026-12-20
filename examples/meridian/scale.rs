//! The balloon festival adds separately streamed, independently shaped
//! meshes above the original district. The same city is used at every step.
use super::*;
use schwartz::cluster::{build_graph_with_proxy, BuildOptions};
use std::path::Path;

const FLEET: usize = 200;
const PALETTE: [V3; 7] = [
    v(0.94, 0.21, 0.095),
    v(0.07, 0.49, 0.60),
    v(0.90, 0.46, 0.06),
    v(0.28, 0.23, 0.61),
    v(0.74, 0.085, 0.16),
    v(0.14, 0.53, 0.34),
    v(0.086, 0.21, 0.37),
];

fn balloon(id: usize, coarse: bool) -> Mesh {
    let mut m = Mesh::default();
    let gores = 12 + id % 9;
    let sides = if coarse { 2 } else { 4 };
    let rings = if coarse { 12 } else { 24 };
    // Vary envelope height, taper, gore count and rib depth independently.
    let height = 0.99 + (id / 9) as f32 * 0.019;
    let taper = 0.18 + (id * 17 % 31) as f32 * 0.006;
    let depth = 0.024 + (id * 7 % 13) as f32 * 0.002;
    let y_bottom = -height * 0.965;
    let point = |strip: usize, step: usize, t: f32| {
        let u = step as f32 / sides as f32;
        let angle = ((strip + step / sides) % gores) as f32 + u.fract();
        let (sx, cx) = (angle * TAU / gores as f32).sin_cos();
        let (sy, cy) = (-1.305 + (PI * 0.5 + 1.305) * t).sin_cos();
        let groove = (PI * u).sin().max(0.0);
        let r = cy.max(0.) * (1. + taper * sy) * (1. + depth * groove);
        v(sx * r, height * sy, cx * r)
    };
    for strip in 0..gores {
        let main = PALETTE[id % PALETTE.len()];
        let alt = if id % 3 == 1 {
            PALETTE[(id + 3) % PALETTE.len()]
        } else {
            CREAM.0
        };
        let stripe = if strip % 2 == 0 { main } else { alt };
        for j in 0..=rings {
            let t = j as f32 / rings as f32;
            let paint = match (12 * j / rings, id % 4) {
                (0 | 1 | 10 | 11, _) => GOLD.0,
                (5 | 6, 0) | (3 | 8, 1) => CREAM.0,
                (4 | 7, 2) => main * 0.68,
                _ => stripe,
            };
            for i in 0..=sides {
                let p = point(strip, i, t);
                let u = i as f32 / sides as f32;
                let tangent = point(strip, i, t + 0.001) - point(strip, i, t - 0.001);
                let around = v(p.z, 0., -p.x);
                let normal = if j == rings {
                    Y
                } else {
                    around.cross(tangent).norm()
                };
                let k = m.vertex(p, normal, [u, t], Finish(paint, 0.));
                if j > 0 && i > 0 {
                    let w = sides as u32 + 1;
                    m.tri(k - w - 1, k - w, k);
                    if j != rings {
                        m.tri(k - w - 1, k, k - 1);
                    }
                }
            }
        }
    }
    let basket = y_bottom - 0.34;
    m.rod(Y * (y_bottom - 0.036), Y * y_bottom, 0.17, 12, BRONZE);
    m.cuboid(Y * basket, v(0.27, 0.18, 0.27), OCHRE);
    for side in [-1., 1.] {
        for other in [-1., 1.] {
            m.rod(
                v(side * 0.115, basket + 0.075, other * 0.115),
                v(side * 0.098, y_bottom, other * 0.098),
                0.009,
                4,
                DARK,
            );
        }
    }
    if !coarse {
        for i in 0..4 {
            m.cuboid(
                Y * (basket - 0.083 + i as f32 * 0.052),
                v(0.285, 0.016, 0.285),
                BRONZE,
            );
        }
        m.rod(
            Y * (y_bottom - 0.145),
            Y * (y_bottom - 0.055),
            0.034,
            12,
            LAMP,
        );
    }
    m
}

pub(super) fn write(dir: &Path) -> Result<(), String> {
    let (level, cells) = build()?;
    let slots = level.meshes.len();
    let district = level
        .meshes
        .iter()
        .map(|m| m.indices.len() / 3)
        .sum::<usize>();
    let actors = cells.iter().flat_map(|cell| &cell.actors);
    let mut instanced = 0usize;
    for actor in actors {
        let index = actor
            .kind
            .checked_sub(100)
            .ok_or("Expected a Meridian custom mesh")?;
        instanced += level.meshes[index as usize].indices.len() / 3;
    }
    if slots + FLEET > 256 {
        return Err("Not enough custom mesh slots".into());
    }
    std::fs::create_dir(dir).map_err(|e| e.to_string())?;
    let save =
        |name: &str, data: &[u8]| std::fs::write(dir.join(name), data).map_err(|e| e.to_string());
    save("city.scw", &level.encode()?)?;
    save("city.scpart", &cook_with_level(PITCH, &cells, &level)?)?;
    let mut records = Vec::new();
    for id in 0..FLEET {
        let full = balloon(id, false);
        let proxy = balloon(id, true);
        let pages = build_graph_with_proxy(
            &full,
            BuildOptions {
                leaf_triangles: 1536,
                weld: true,
            },
            &proxy,
            0.13,
        )
        .map_err(|e| e.to_string())?;
        let name = format!("fleet-{id:03}.scmesh");
        save(&name, &pages)?;
        let triangles = full.indices.len() / 3;
        let root = proxy.indices.len() / 3;
        let slot = slots + id;
        records.push(format!(
            r#"{{"file":"{name}","slot":{slot},"triangles":{triangles},"root":{root}}}"#
        ));
    }
    let list = records.join(",\n");
    let bank = format!(
        r#"{{"districtUnique":{district},"districtInstances":{instanced},"districtMeshes":{slots},"assets":[{list}]}}"#
    );
    save("fleet.json", bank.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn different_shapes_even_without_paint() {
        let mut positions = std::collections::BTreeSet::new();
        for id in 0..FLEET {
            let full = balloon(id, false);
            let root = balloon(id, true);
            assert!(full.indices.len() > root.indices.len());
            assert!(full.indices.len() / 3 > 1536);
            let geometry: Vec<_> = full
                .verts
                .iter()
                .map(|p| p.p.array().map(f32::to_bits))
                .collect();
            assert!(positions.insert(geometry));
        }
    }
}
