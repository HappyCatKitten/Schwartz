//! Replay an existing archive with every page resident. For each changed
//! surface use same-material, bidirectional nearest-point witnesses. The
//! witnesses are sampled independently of the builder's envelope.
use super::super::{check_graph, Catalog, Cut, View};
use super::{centroid, charts, normal, witness, Mesh, V3};
use std::error::Error;

const FOCAL: f32 = 720.;
const LIMIT: f32 = 2.;
const FRAMES: usize = 241;

fn leaves(cat: &Catalog, pages: &[Mesh], id: u32, out: &mut Mesh) {
    let node = &cat.nodes[id as usize];
    if node.is_leaf() {
        let m = &pages[id as usize];
        let base = out.verts.len() as u32;
        out.verts.extend_from_slice(&m.verts);
        out.indices.extend(m.indices.iter().map(|&x| x + base));
    } else {
        for child in node.children {
            leaves(cat, pages, child, out);
        }
    }
}

fn pairs(a: &Mesh, b: &Mesh, oriented: bool) -> Result<Vec<[V3; 2]>, Box<dyn Error>> {
    let (a, b) = (charts(a)?, charts(b)?);
    if !a.keys().eq(b.keys()) {
        return Err("lost material on a parent page".into());
    }
    let mut result = Vec::new();
    for (from, to) in [(&a, &b), (&b, &a)] {
        for (style, src) in from {
            let dst = &to[style];
            for &t in src.faces.iter().step_by(src.faces.len().div_ceil(512)) {
                let n = if oriented { normal(t) } else { V3::default() };
                for p in [t[0], t[1], t[2], centroid(t)] {
                    let mut nearest = (f32::INFINITY, usize::MAX);
                    dst.aligned(0, p, n, &mut nearest);
                    if !nearest.0.is_finite() {
                        return Err("missing oriented witness".into());
                    }
                    result.push([p, witness(p, dst.faces[nearest.1])]);
                }
            }
        }
    }
    Ok(result)
}

fn project(eye: V3, p: V3) -> Option<[f32; 2]> {
    let d = eye - p;
    let x = FOCAL * d.x / d.z;
    let y = FOCAL * d.y / d.z;
    (d.z > 0. && x.abs() <= 640. && y.abs() <= 360.).then_some([x, y])
}

pub(crate) fn audit(bytes: &[u8], proxy: bool, reference: bool) -> Result<(), Box<dyn Error>> {
    let c = Catalog::parse(bytes)?;
    if proxy {
        if c.nodes.len() != 3 {
            return Err("expected one authored root and two exact leaves".into());
        }
    } else {
        check_graph(&c, bytes)?;
    }
    let pages = (0..c.nodes.len())
        .map(|i| c.mesh(i as u32, bytes))
        .collect::<Result<Vec<_>, _>>()?;
    let root = &c.nodes[0];
    let mut samples = Vec::with_capacity(c.nodes.len());
    let mut local_excess = 0.0f32;
    for (i, node) in c.nodes.iter().enumerate() {
        let mut probes = Vec::new();
        if !node.is_leaf() {
            let mut original = Mesh::default();
            leaves(&c, &pages, i as u32, &mut original);
            probes = pairs(&original, &pages[i], proxy)?;
            for [a, b] in &probes {
                local_excess = local_excess.max((*a - *b).len() - node.error);
            }
        }
        samples.push(probes);
    }
    let mut cut = Cut::default();
    let mut last = Vec::new();
    let mut transitions = 0;
    let mut draws = 0u64;
    let mut attempted = 0u64;
    let mut violations = 0u64;
    let mut peak = 0.0f32;
    let mut declared = 0.0f32;
    let mut cover = vec![false; c.nodes.len()];
    let mut saw_root = false;
    let mut saw_all = false;
    let mut trace = Vec::with_capacity(FRAMES);
    for frame in 0..FRAMES {
        let t = frame as f32 / (FRAMES - 1) as f32;
        let phase = t * std::f32::consts::TAU;
        let distance = 2f32.powf(4.5 + 6.5 * phase.cos());
        let eye = root.center
            + schwartz::math::v(phase.sin() * 0.22, phase.cos() * 0.12, distance) * root.radius;
        let view = View {
            eye,
            frustum: None,
            focal_px: FOCAL,
            threshold: LIMIT,
            pages: u32::MAX,
            triangles: u32::MAX,
        }
        .for_viewport(1280, 720);
        cut.update(&c, view, |_| true);
        if cut.fallbacks != 0
            || cut.limited != 0
            || !cut.requests.is_empty()
            || cut.max_error_px > LIMIT + 1.0e-5
        {
            return Err("unavailable pages or budget denial on a resident zoom".into());
        }
        cut.draw.sort_unstable();
        if !last.is_empty() && cut.draw != last {
            transitions += 1;
        }
        last.clone_from(&cut.draw);
        saw_root |= cut.draw == [0];
        saw_all |= cut.draw.iter().all(|&id| c.nodes[id as usize].is_leaf());
        draws += u64::from(cut.triangles);
        declared = declared.max(cut.max_error_px);
        cover.fill(false);
        let mut source = 0;
        let mut frame_peak = 0.0f32;
        let start = attempted;
        for &id in &cut.draw {
            let i = id as usize;
            if std::mem::replace(&mut cover[i], true) {
                return Err("duplicate page".into());
            }
            let mut cursor = i;
            while cursor != 0 {
                cursor = c.nodes[cursor].parent as usize;
                if cover[cursor] {
                    return Err("overlapping parent and child".into());
                }
            }
            source += c.nodes[i].source_triangles;
            for &[a, b] in &samples[i] {
                if let (Some(p), Some(q)) = (project(eye, a), project(eye, b)) {
                    attempted += 1;
                    let delta = (p[0] - q[0]).hypot(p[1] - q[1]);
                    peak = peak.max(delta);
                    frame_peak = frame_peak.max(delta);
                    violations += u64::from(delta > LIMIT + 1.0e-4);
                }
            }
        }
        if source != c.source_triangles {
            return Err("missing patch in cover".into());
        }
        trace.push(format!(
            "[{frame_peak},{},{},{}]",
            cut.triangles,
            attempted - start,
            cut.draw.iter().all(|&id| c.nodes[id as usize].is_leaf())
        ));
    }
    if !saw_root || !saw_all || transitions < 2 || attempted == 0 {
        return Err("zoom did not exercise coarse and exact surfaces".into());
    }
    let rows = trace.join(",");
    println!(
        r#"{{"frames":{FRAMES},"transitions":{transitions},"triangles_sum":{draws},"projected_pairs":{attempted},"limit_px":{LIMIT},"sample_peak_px":{peak},"selected_bound_peak_px":{declared},"samples_over_limit":{violations},"local_excess":{local_excess},"root_error":{},"root_triangles":{},"source_triangles":{},"pages":{},"bytes":{},"zoom":[{rows}]}}"#,
        root.error,
        root.triangles,
        c.source_triangles,
        c.nodes.len(),
        bytes.len()
    );
    if !reference && (violations != 0 || local_excess > 1.0e-5 * root.radius) {
        return Err("witness exceeded the declared bound".into());
    }
    Ok(())
}
