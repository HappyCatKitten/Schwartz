//! A folded copper canopy and an independent one-page full-resolution control.
//! Both archives contain the same positions, UVs and vertex normals.
use schwartz::{
    cluster::{build_with, BuildOptions, Catalog},
    math::{v, V3, Y},
    mesh::{Finish, Mesh},
};
use std::path::PathBuf;

fn roof() -> Mesh {
    let mut m = Mesh::default();
    let (nx, nz) = (48u32, 16u32);
    let point = |i: u32, j: u32, k: u32| {
        let x = i as f32 / nx as f32 * 2. - 1.;
        let z = j as f32 / nz as f32 * 2. - 1.;
        let seam = [0., 0.035, 0.105, 0.035][(i % 4) as usize];
        let h = 1.32 * (1. - z.abs()) + 0.48 * x.powi(4) + seam;
        v(x * 4.25, h - 0.18 * k as f32, z * 2.15)
    };
    let palette = [
        Finish(v(0.11, 0.49, 0.48), 1.),
        Finish(v(0.91, 0.33, 0.075), 1.),
    ];
    for k in 0..2 {
        for j in 0..=nz {
            for i in 0..=nx {
                let p = point(i, j, k);
                let a = m.vertex(p, Y, [p.x, p.z], palette[k as usize]);
                if i > 0 && j > 0 {
                    let b = a - nx - 1;
                    if k == 0 {
                        m.quad(b - 1, a - 1, a, b);
                    } else {
                        m.quad(b - 1, b, a, a - 1);
                    }
                }
            }
        }
    }
    let rim = Finish(v(0.94, 0.72, 0.36), 1.);
    let mut edge = |a: (u32, u32), b: (u32, u32)| {
        let p = |(i, j), k| -> V3 { point(i, j, k) };
        m.panel([p(a, 0), p(b, 0), p(b, 1), p(a, 1)], rim);
    };
    for i in 0..nx {
        edge((i, 0), (i + 1, 0));
        edge((i + 1, nz), (i, nz));
    }
    for j in 0..nz {
        edge((nx, j), (nx, j + 1));
        edge((0, j + 1), (0, j));
    }
    m.normals();
    m
}
fn main() {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("Pass the output directory"),
    );
    std::fs::create_dir_all(&out).unwrap();
    let mesh = roof();
    for (name, leaf_triangles) in [("roof", 128), ("full", 4096)] {
        let data = build_with(
            &mesh,
            BuildOptions {
                leaf_triangles,
                ..Default::default()
            },
        )
        .unwrap();
        let catalog = Catalog::parse(&data).unwrap();
        assert_eq!(catalog.nodes.len() == 1, name == "full");
        assert!(catalog.nodes.len() <= 127);
        println!(
            "{name}: {} pages, {} root triangles, {} source triangles",
            catalog.nodes.len(),
            catalog.nodes[0].triangles,
            catalog.source_triangles
        );
        std::fs::write(out.join(format!("{name}.scmesh")), data).unwrap();
    }
}
