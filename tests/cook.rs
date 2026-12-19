//! Offline cooker fixtures. Exercise the same argument parser and file
//! publisher as the CLI. All geometry and texture data are local.
#![cfg(all(
    feature = "clusters",
    feature = "levels",
    feature = "models",
    feature = "partition",
    not(target_arch = "wasm32")
))]

#[path = "../examples/cook/tool.rs"]
mod tool;
use schwartz::{
    cluster,
    level::Level,
    math::{v, ONE, X, Y, Z, ZERO},
    mesh::{Mesh, BASE},
    partition,
    scene::{self, kind, Actor},
    terrain::STAGE,
};
use std::{
    ffi::OsString,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let path = std::env::temp_dir().join(format!(
            "schwartz-cook-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn save(&self, name: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), bytes).unwrap();
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
    fn text(&self, name: &str) -> String {
        String::from_utf8(self.read(name)).unwrap()
    }
    fn run(&self, file: &str, out: &str, options: &[&str]) -> Result<String, String> {
        let mut args = vec![
            self.0.join(file).into_os_string(),
            OsString::from("--out"),
            self.0.join(out).into_os_string(),
        ];
        args.extend(options.iter().map(OsString::from));
        tool::run(args)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn grid(n: u32) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let v0 = j as f32 / n as f32;
            let k = m.vertex(v(u * 2. - 1., v0 * 2. - 1., 0.), Z, [u, v0], BASE);
            if i > 0 && j > 0 {
                m.quad(k - n - 2, k - n - 1, k, k - 1);
            }
        }
    }
    m
}
fn add(level: &mut Level, kind: u32, id: u32, p: schwartz::math::V3) -> &mut Actor {
    let mut a = Actor::new(kind, p);
    a.id = id;
    level.scene.spawn(a).unwrap();
    level.scene.actors.last_mut().unwrap()
}

fn fixture() -> Level {
    let mut l = Level::new(STAGE, 53);
    let mut small = Mesh::default();
    small.cuboid(X * 0.52, ONE, BASE);
    let prop = l.register(small).unwrap();
    let dense = l.register(grid(24)).unwrap();
    add(&mut l, dense, 82, ZERO);
    add(&mut l, dense, 88, X * 6.);
    add(&mut l, kind::BOX, 97, v(2., 0., 1.));
    add(&mut l, prop, 23, v(1., 0., 0.));
    add(&mut l, kind::BOX, 76, v(-8.1, 0., 0.));
    add(&mut l, kind::BEAM, 33, v(8., 0., 0.));
    add(&mut l, kind::BOX, 53, X * 5.);
    add(&mut l, kind::BOX, 5, X * 7.);
    let link = add(&mut l, kind::BOX, 2, -X);
    link.action = scene::SWITCH;
    link.link = 5;
    add(&mut l, kind::BOX, 8, Y + Z * 18.).body = scene::DYNAMIC;
    add(&mut l, kind::SPAWN, 3, -Y - Z * 18.);
    add(&mut l, kind::BOX, 7, -Z).phase = 0.37;
    add(&mut l, kind::BOX, 31, -X * 5.).flags = scene::HIDDEN;
    l
}

#[test]
fn separate_pages_cells_and_gameplay_preserve_ids_and_geometry() {
    let t = Temp::new();
    let mut l = fixture();
    let before = l.encode().unwrap();
    t.save("source.scw", &before);
    let options = [
        "--cells",
        "16",
        "--keep",
        "53",
        "--leaf",
        "64",
        "--title",
        "A \"quoted\" \\ town",
        "--objective",
        "Line 1\nLine 2",
    ];
    for target in ["a", "b"] {
        t.run("source.scw", target, &options).unwrap();
    }
    for name in [
        "game.scw",
        "game.toml",
        "world.scpart",
        "slot-001.scmesh",
        "cook.json",
    ] {
        assert_eq!(t.read(&format!("a/{name}")), t.read(&format!("b/{name}")));
    }
    assert_eq!(t.read("source.scw"), before);
    let stage = Level::decode(&t.read("a/game.scw")).unwrap();
    let ids: Vec<_> = stage.scene.actors.iter().map(|a| a.id).collect();
    assert_eq!(ids, [82, 88, 53, 5, 2, 8, 3, 7, 31]);
    for actor in &stage.scene.actors {
        let original = l.scene.actors.iter().find(|x| x.id == actor.id).unwrap();
        assert_eq!(actor.encode(), original.encode());
    }
    assert_eq!(stage.scene.camera.encode(), l.scene.camera.encode());
    assert_eq!(stage.scene.settings, l.scene.settings);

    let pages = t.read("a/slot-001.scmesh");
    let archive = cluster::Catalog::parse(&pages).unwrap();
    let root = archive.mesh(0, &pages).unwrap();
    assert!(root.indices.len() < l.meshes[1].indices.len());
    assert_eq!(root.verts, stage.meshes[1].verts);
    assert_eq!(root.indices, stage.meshes[1].indices);
    assert_eq!(stage.meshes[0].verts, l.meshes[0].verts);
    let mut leaves = 0;
    for (i, n) in archive.nodes.iter().enumerate() {
        let page = archive.mesh(i as u32, &pages).unwrap();
        if n.is_leaf() {
            leaves += page.indices.len();
        }
    }
    assert_eq!(leaves, l.meshes[1].indices.len());

    let world = t.read("a/world.scpart");
    let asset = partition::Asset::from_bytes(world.clone()).unwrap();
    let cat = asset.catalog();
    cat.validate_level(&stage).unwrap();
    assert_eq!(cat.custom_slots(), [0]);
    assert_eq!((cat.actors, cat.proxies), (4, 4));
    let cell = cat.find(0, 0).unwrap();
    assert_eq!(
        (cat.find(-1, 0), cell, cat.find(1, 0)),
        (Some(0), 1, Some(2))
    );
    let detail = cat
        .decode(cell, &world[cat.cell(cell).unwrap().range()])
        .unwrap();
    assert_eq!(
        (detail[0].id, detail[0].kind, detail[1].id),
        (1, kind::CUSTOM, 2)
    );
    assert_eq!(detail[1].pos, v(2., 0., 1.));
    let mut streaming = partition::Stream::new(asset);
    streaming.update(ZERO);
    assert_eq!(streaming.stats().actors, 4);
    streaming.set_hidden(cell, 1, true).unwrap();
    streaming.update(ZERO);
    assert_eq!(streaming.stats().overrides, 1);
    streaming.update(Z * 300.);
    assert_eq!(streaming.stats().actors, 0);
    assert!(streaming
        .proxies()
        .iter()
        .all(|a| a.kind != kind::CUSTOM || !a.is_visible()));

    let manifest = t.text("a/game.toml");
    assert!(manifest.contains("title = \"A \\\"quoted\\\" \\\\ town\""));
    assert!(manifest.contains("1 = \"slot-001.scmesh\""));
    assert!(manifest.contains("modules = [\"gameplay\"]"));
    assert!(manifest.contains("Line 1\\u000aLine 2"));
    let map = t.text("a/cook.json");
    assert!(
        map.contains("\"id\": 23, \"base\": false, \"cell\": 1, \"x\": 0, \"z\": 0, \"local\": 1")
    );
    assert!(!map.contains(t.0.to_str().unwrap()));
    // A source reorder keeps every cell-local identifier stable.
    l.scene.actors.reverse();
    t.save("reverse.scw", l.encode().unwrap());
    t.run("reverse.scw", "c", &options).unwrap();
    assert_eq!(world, t.read("c/world.scpart"));
    assert_eq!(map, t.text("c/cook.json"));
}

#[test]
fn dense_cells_keep_the_largest_proxy_ids_and_the_startup_anchor() {
    let t = Temp::new();
    let mut l = Level::new(STAGE, 0);
    for i in (1..=270).rev() {
        add(&mut l, kind::BOX, i, X * (i as f32 * 0.025)).size = ONE * (1. + i as f32 * 0.001);
    }
    t.save("dense.scw", l.encode().unwrap());
    t.run("dense.scw", "d", &["--cells", "32"]).unwrap();
    let base = Level::decode(&t.read("d/game.scw")).unwrap();
    assert_eq!(base.scene.actors[0].id, 1);
    let cat = partition::Catalog::parse(&t.read("d/world.scpart")).unwrap();
    assert_eq!((cat.actors, cat.proxies), (269, 256));
    assert_eq!(cat.proxies(0).next().unwrap().id, 269);
    assert!(cat.proxies(0).all(|a| a.id >= 14));
    assert!(t.text("d/cook.json").contains("\"proxyKind\": null"));
}

#[test]
fn small_import_skips_attachments_and_explicit_all_still_streams() {
    let t = Temp::new();
    t.save("one.OBJ", "v -1 -2 0\nv 1 -2 0\nv 0 2 0\nf 1 2 3\n");
    t.run("one.OBJ", "base", &[]).unwrap();
    let bytes = t.read("base/game.scw");
    let l = Level::decode(&bytes).unwrap();
    assert_eq!(l.scene.actors[0].kind, kind::CUSTOM);
    assert!(!t.text("base/game.toml").contains("geometry"));
    assert!(t.text("base/cook.json").contains("\"scale\": 0.93"));
    t.run("one.OBJ", "split", &["--pages", "all", "--compact"])
        .unwrap();
    let pages = t.read("split/slot-000.scmesh");
    let cat = cluster::Catalog::parse(&pages).unwrap();
    assert_eq!(cat.nodes.len(), 1);
    assert_eq!(cat.mesh(0, &pages).unwrap().indices.len(), 3);
    t.save("copy.scw", bytes.clone());
    t.run("copy.scw", "copy", &["--pages", "none"]).unwrap();
    assert_eq!(t.read("copy/game.scw"), bytes);
}

fn glb() -> Vec<u8> {
    let mut json=br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]}"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut data = b"glTF".to_vec();
    let header = [
        2u32,
        28 + json.len() as u32 + 36,
        json.len() as u32,
        0x4e4f534a,
    ];
    for n in header {
        data.extend(n.to_le_bytes());
    }
    data.extend(json);
    for n in [36u32, 0x004e4942] {
        data.extend(n.to_le_bytes());
    }
    for p in [ZERO, X, Y] {
        for f in p.array() {
            data.extend(f.to_le_bytes());
        }
    }
    data
}

#[test]
fn checked_glb_and_rejected_inputs_do_not_overwrite_files() {
    let t = Temp::new();
    t.save("tri.glb", glb());
    t.run("tri.glb", "valid", &["--pages", "all"]).unwrap();
    assert_eq!(
        Level::decode(&t.read("valid/game.scw")).unwrap().meshes[0]
            .indices
            .len(),
        3
    );
    assert!(t.text("valid/cook.json").contains("\"format\": \"glb\""));
    t.save("valid/game.scw", "never overwrite");
    assert!(t.run("tri.glb", "valid", &[]).is_err());
    assert_eq!(t.read("valid/game.scw"), b"never overwrite");
    assert!(t.run("tri.glb", "tri.glb", &[]).is_err());
    assert_eq!(t.read("tri.glb"), glb());
    for opts in [
        &["--leaf", "31"][..],
        &["--cells", "NaN"],
        &["--keep", "0"],
        &["--keep", "2", "--cells", "10"],
        &["--pages", "1"],
        &["--pages", "0,0"],
        &["--compact", "--pages", "none"],
        &["--leaf", "128", "--leaf", "1024"],
        &["--unknown"],
        &["--title", "--compact"],
        &["--texture", ""],
        &["--objective", "--help"],
    ] {
        assert!(t.run("tri.glb", "no", opts).is_err(), "{opts:?}");
        assert!(!t.0.join("no").exists());
    }
    for bad in ["bad.obj", "bad.glb", "bad.scw", "unsupported.txt"] {
        t.save(bad, b"not a level");
        assert!(t.run(bad, "no", &[]).is_err());
        assert!(!t.0.join("no").exists());
    }
}

#[cfg(feature = "texture_stream")]
#[test]
fn attached_texture_survives_runtime_mount_and_late_errors_roll_back() {
    use schwartz::texture_stream::{self, Asset, Cache, Demand};
    let t = Temp::new();
    let mut image = vec![0u8; 256 * 128 * 4];
    for (i, p) in image.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *p = [i as u8, (i / 256) as u8, 134, 255];
    }
    let bytes = texture_stream::cook(256, 128, &image).unwrap();
    let texture = t.0.join("tile.sctex");
    t.save("tile.sctex", &bytes);
    let params = ["--texture", texture.to_str().unwrap(), "--pages", "all"];
    t.save(
        "uv.obj",
        "v -1 -1 0\nv 1 -1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0.5 1\nf 1/1 2/2 3/3\n",
    );
    t.save("no-uv.glb", glb());
    let reason = t.run("no-uv.glb", "no", &params).unwrap_err();
    assert!(reason.contains("UVs"), "{reason}");
    assert!(!t.0.join("no").exists());
    t.run("uv.obj", "textured", &params).unwrap();
    assert_eq!(t.read("textured/material.sctex"), bytes);
    let l = Level::decode(&t.read("textured/game.scw")).unwrap();
    assert_eq!(l.scene.actors[0].mat.texture, scene::finish::STREAMED);
    assert!(t
        .text("textured/game.toml")
        .contains("texture = \"material.sctex\""));
    let mut cache = Cache::new(Asset::open(t.0.join("textured/material.sctex")).unwrap());
    cache.update(&[Demand {
        min: [0., 0.],
        max: [1., 1.],
        mip: 0,
    }]);
    assert_eq!(cache.stats().resident, 3);
    assert_eq!(cache.stats().faults, 0);

    let mut mixed = fixture();
    t.save("mixed.scw", mixed.encode().unwrap());
    assert!(t.run("mixed.scw", "no", &params).is_err());
    // Keep an ordinary UV mesh in the world pack next to a different
    // virtual mesh. The two paths must never target the same slot.
    mixed.scene.actors[3].mat.texture = scene::finish::STREAMED;
    t.save("mixed.scw", mixed.encode().unwrap());
    assert!(t.run("mixed.scw", "no", &[]).is_err());
    t.run(
        "mixed.scw",
        "yes",
        &[
            "--texture",
            texture.to_str().unwrap(),
            "--pages",
            "1",
            "--cells",
            "16",
        ],
    )
    .unwrap();
    let stage = Level::decode(&t.read("yes/game.scw")).unwrap();
    let packed = partition::Asset::from_bytes(t.read("yes/world.scpart")).unwrap();
    packed.catalog().validate_level(&stage).unwrap();
    assert_eq!(packed.catalog().custom_slots(), [0]);
    let mut stream = partition::Stream::new(packed);
    stream.update(ZERO);
    assert!(stream
        .actors()
        .iter()
        .any(|a| a.kind == kind::CUSTOM && a.mat.texture == scene::finish::STREAMED));
    assert!(t.text("yes/game.toml").contains("slot-001.scmesh"));
    assert_eq!(t.read("yes/material.sctex"), bytes);
    let mut corrupt = bytes;
    *corrupt.last_mut().unwrap() ^= 1;
    t.save("tile.sctex", corrupt);
    let error = t.run("uv.obj", "partial", &params).unwrap_err();
    assert!(error.contains("SCTILE page"), "{error}");
    assert!(!t.0.join("partial").exists());
}

#[cfg(not(feature = "texture_stream"))]
#[test]
fn disabled_texture_module_reports_the_needed_feature() {
    let t = Temp::new();
    t.save("tri.glb", glb());
    let reason = t
        .run("tri.glb", "no", &["--texture", "tile.sctex"])
        .unwrap_err();
    assert!(reason.contains("texture_stream"));
    assert!(!t.0.join("no").exists());
}
#[test]
fn off_center_proxy_uses_rotated_scaled_bounds_and_detail_keeps_metadata() {
    let t = Temp::new();
    let mut l = Level::new(STAGE, 3);
    add(&mut l, kind::BOX, 1, Y);
    let mut m = grid(12);
    let center = v(2., -0.5, 4.);
    for vertex in &mut m.verts {
        vertex.p += center;
    }
    let kind = l.register(m).unwrap();
    let a = add(&mut l, kind, 2, v(-1.5, 0., 2.));
    a.rot = Y * 90.;
    a.size = v(1.5, 2., 2.5);
    a.mat.texture = scene::finish::PATINA;
    a.friction = 1.6;
    a.shape = 2;
    a.bounce = 0.17;
    a.range = 72.;
    let expected = *a;
    t.save("offset.scw", l.encode().unwrap());
    t.run("offset.scw", "d", &["--cells", "32", "--pages", "none"])
        .unwrap();
    let world = t.read("d/world.scpart");
    let cat = partition::Catalog::parse(&world).unwrap();
    let coarse = cat.proxies(0).next().unwrap();
    assert_eq!(
        (coarse.kind, coarse.id, coarse.body),
        (kind::BOX, 1, scene::GHOST)
    );
    assert_eq!(coarse.mat, expected.mat);
    assert_eq!(coarse.rot, expected.rot);
    assert_eq!(coarse.size, v(3., 4., 0.005));
    assert!((coarse.pos - v(8.5, -1.0, -1.0)).len() < 0.00001);
    let detail = cat.decode(0, &world[cat.cell(0).unwrap().range()]).unwrap();
    assert_eq!(detail[0].encode(), Actor { id: 1, ..expected }.encode());
    assert!(t.text("d/game.toml").contains("finishes"));
}

#[test]
fn oversize_cell_fails_before_publication_and_can_be_split() {
    let t = Temp::new();
    let mut l = Level::new(STAGE, 0);
    for id in 1..=3122 {
        let x = if id % 2 == 0 { -4. } else { 4. };
        let mut a = Actor::new(kind::BOX, v(x, 0., 0.));
        a.id = id;
        l.scene.actors.push(a);
    }
    t.save("crowd.scw", l.encode().unwrap());
    let reason = t.run("crowd.scw", "d", &["--cells", "32"]).unwrap_err();
    assert!(reason.contains("streaming budget"), "{reason}");
    assert!(!t.0.join("d").exists());
    t.run("crowd.scw", "d", &["--cells", "4"]).unwrap();
    let cat = partition::Catalog::parse(&t.read("d/world.scpart")).unwrap();
    assert_eq!(cat.cells().len(), 2);
    assert_eq!(cat.actors, 3121);
}

#[test]
fn decoded_source_adjustments_are_reported_without_rewriting_the_input() {
    let t = Temp::new();
    let mut l = Level::new(STAGE, 0);
    add(&mut l, kind::BOX, 23, X).size = ONE * 1234.;
    let src = l.encode().unwrap();
    t.save("large.scw", &src);
    let summary = t.run("large.scw", "d", &[]).unwrap();
    assert!(summary.contains("noncanonical"));
    assert!(t.text("d/cook.json").contains("\"canonicalized\": true"));
    let checked = Level::decode(&t.read("d/game.scw")).unwrap();
    assert_eq!(checked.scene.actors[0].size, ONE * 1000.);
    assert_eq!(t.read("large.scw"), src);
}
#[test]
fn start_supports_survive_without_a_single_completed_request() {
    let t = Temp::new();
    let mut l = Level::new(STAGE, 0);
    l.scene.settings[scene::field::FLY] = 0.;
    add(&mut l, kind::SPAWN, 6, v(0., 2., 4.));
    let bridge = add(&mut l, kind::PLATFORM, 7, v(0., 1.5, 0.));
    bridge.rot = Y * 90.;
    bridge.size = v(10., 1., 2.);
    let body = add(&mut l, kind::BOX, 8, v(8., 3., 1.));
    body.size = v(2., 2., 2.);
    body.body = scene::DYNAMIC;
    add(&mut l, kind::BOX, 9, v(8., 1., 1.)).size = ONE * 2.;
    add(&mut l, kind::BOX, 10, v(13., 1., 1.));
    t.save("start.scw", l.encode().unwrap());
    t.run("start.scw", "d", &["--cells", "32"]).unwrap();
    let stage = Level::decode(&t.read("d/game.scw")).unwrap();
    assert_eq!(
        stage.scene.actors.iter().map(|a| a.id).collect::<Vec<_>>(),
        [6, 7, 8, 9]
    );
    assert_eq!(
        t.text("d/cook.json").matches("startup-collision").count(),
        2
    );
    let world = t.read("d/world.scpart");
    let bytes = partition::Catalog::prefix_len(&world).unwrap();
    let mut stream = partition::Stream::new(partition::Asset::external(&world[..bytes]).unwrap());
    stream.update(ZERO);
    assert!(stream.actors().is_empty());
    assert_eq!(stream.stats().pending, 1);
    #[cfg(feature = "gameplay")]
    {
        let mut game = schwartz::runtime::Game::new(&stage.scene, &[], false);
        game.sync_partition(&stream);
        for _ in 0..180 {
            game.tick(&stage.scene, 1. / 60., Default::default());
        }
        assert!(game.player.grounded);
        assert!((game.player.feet.y - 2.).abs() < 0.01);
    }
}
#[cfg(feature = "texture_stream")]
#[test]
fn large_project_supports_independent_disk_ranges_for_every_attachment() {
    use schwartz::texture_stream as vt;
    use std::{
        io::{Read, Seek, SeekFrom},
        ops::Range,
    };
    let t = Temp::new();
    let mut l = Level::new(STAGE, 4);
    let uv = l.register(grid(1)).unwrap();
    let mut m = grid(256);
    for a in &mut m.verts {
        a.p.z = (a.p.x * 16.).cos() * (a.p.y * 12.).sin() * 0.16;
    }
    m.normals();
    let dense = l.register(m).unwrap();
    let mut image = Actor::new(uv, v(-1.35, 1.9, 0.));
    image.size = ONE * 1.35;
    image.mat.texture = scene::finish::STREAMED;
    image.mat.color = ONE;
    l.scene.spawn(image).unwrap();
    let mut surface = Actor::new(dense, v(1.35, 1.9, 0.));
    surface.size = ONE * 1.35;
    surface.mat.color = v(0.16, 0.33, 0.92);
    l.scene.spawn(surface).unwrap();
    for z in 0..32 {
        for x in -32..32 {
            l.scene
                .spawn(Actor::new(
                    kind::BOX,
                    v(x as f32 * 4., 0.5, -1. - z as f32 * 4.),
                ))
                .unwrap();
        }
    }
    l.scene.camera = scene::Camera::new(v(0., 2., 6.), v(0., 1.7, 0.), 52.);
    let source = l.encode().unwrap();
    t.save("all.scw", &source);
    let mut image = vec![0; 512 * 256 * 4];
    for (i, p) in image.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *p = [(i % 512 / 2) as u8, (i / 512) as u8, 134, 255];
    }
    t.save("tiles.sctex", vt::cook(512, 256, &image).unwrap());
    let tex = t.0.join("tiles.sctex");
    t.run(
        "all.scw",
        "d",
        &[
            "--cells",
            "8",
            "--leaf",
            "512",
            "--pages",
            "1",
            "--compact",
            "--keep",
            "1",
            "--texture",
            tex.to_str().unwrap(),
        ],
    )
    .unwrap();
    let root = t.read("d/game.scw");
    let game = Level::decode(&root).unwrap();
    assert!(root.len() < source.len() / 8);
    assert_eq!(game.scene.actors.len(), 2);

    // Every decoder receives only the directory and one remote record.
    let read = |file: &str, range: Range<usize>| {
        let mut f = fs::File::open(t.0.join("d").join(file)).unwrap();
        f.seek(SeekFrom::Start(range.start as u64)).unwrap();
        let mut bytes = vec![0; range.len()];
        f.read_exact(&mut bytes).unwrap();
        bytes
    };
    let mesh = "slot-001.scmesh";
    let end = cluster::Catalog::prefix_len(&read(mesh, 0..cluster::HEADER_BYTES)).unwrap();
    let hierarchy = cluster::Catalog::parse(&read(mesh, 0..end)).unwrap();
    let id = hierarchy.nodes.len() - 1;
    assert!(id >= 128);
    assert_eq!(hierarchy.source_triangles, 131072);
    let node = &hierarchy.nodes[id];
    let last = hierarchy
        .decode(id as u32, &read(mesh, node.range()))
        .unwrap();
    assert!(node.is_leaf() && !last.indices.is_empty());
    assert_eq!(
        hierarchy
            .decode(0, &read(mesh, hierarchy.nodes[0].range()))
            .unwrap()
            .verts,
        game.meshes[1].verts
    );

    let world = "world.scpart";
    let end = partition::Catalog::prefix_len(&read(world, 0..partition::HEADER_BYTES)).unwrap();
    let layout = partition::Catalog::parse(&read(world, 0..end)).unwrap();
    layout.validate_level(&game).unwrap();
    assert_eq!(layout.actors, 2048);
    assert_eq!(layout.cells().len(), 561);
    let cell = layout.find(-16, 0).unwrap();
    let actors = layout
        .decode(cell, &read(world, layout.cell(cell).unwrap().range()))
        .unwrap();
    assert_eq!(actors[0].pos, v(-128., 0.5, -1.));

    let file = "material.sctex";
    let end = vt::Catalog::prefix_len(&read(file, 0..vt::HEADER_BYTES)).unwrap();
    let texture = vt::Catalog::parse(&read(file, 0..end)).unwrap();
    let key = texture.page(0, 3, 1).unwrap();
    let page = read(file, texture.range(key).unwrap());
    texture.validate(key, &page).unwrap();
    assert_eq!(texture.pages, 11);
    println!(
        "{} source bytes to {} base bytes, {} mesh pages, {} cells, {} tiles.",
        source.len(),
        root.len(),
        hierarchy.nodes.len(),
        layout.cells().len(),
        texture.pages
    );
}
