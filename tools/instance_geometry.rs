//! Split a SCWORLD near tier at virtual-slot boundaries. All retained ranges
//! remain ordinary SCWORLD levels. Selected slots also get a lossless SCMESH.
//! See examples/showcase/geometry.py for the packager.
use schwartz::{
    cluster::{
        build_graph, build_graph_bounded, build_graph_with_proxy, build_with, repack_pages,
        BuildOptions, Catalog,
    },
    level::Level,
    mesh::{Mesh, Vertex},
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;

#[allow(dead_code)]
#[path = "../examples/cluster_bench/quality.rs"]
mod quality;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Attributes = [u32; 12];

fn attributes(v: &Vertex) -> Attributes {
    [
        v.p.x, v.p.y, v.p.z, v.n.x, v.n.y, v.n.z, v.uv[0], v.uv[1], v.tint.x, v.tint.y, v.tint.z,
        v.style,
    ]
    .map(f32::to_bits)
}

// Match the complete oriented triangle multiset, including every UV seam,
// material, normal and signed tangent angle. Strip coding may rotate corners.
fn triangles(m: &Mesh, set: &mut HashMap<[Attributes; 3], i32>, sign: i32) {
    for indices in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = indices.map(|i| attributes(&m.verts[i as usize]));
        *set.entry([a, b, c].min([b, c, a]).min([c, a, b]))
            .or_default() += sign;
    }
}

fn archive(
    mesh: &Mesh,
    slot: usize,
    dir: &Path,
    graph: bool,
    bounded: bool,
    page_codec: bool,
    proxy: Option<&Mesh>,
) -> Result<()> {
    // Instanced landscapes reserve the second UV for wind and cable width.
    // Culling a deformed mesh would require correspondingly enlarged bounds.
    if std::iter::once(mesh)
        .chain(proxy)
        .flat_map(|m| &m.verts)
        .any(|a| a.style < 32. || a.style.fract() != 0. || a.tint.x != 0. || a.tint.y != 0.)
    {
        return Err(format!("Slot {slot} is not a rigid UV landscape mesh").into());
    }
    let bytes = if let Some(proxy) = proxy {
        let count = mesh.indices.len() as u32 / 3;
        if !(33..=131_072).contains(&count)
            || proxy.indices.len() >= mesh.indices.len()
            || proxy.indices.len() > 65_536 * 3
        {
            return Err(
                format!("Slot {slot} requires one smaller root and two detail pages").into(),
            );
        }
        let styles = |m: &Mesh| {
            m.indices
                .iter()
                .map(|&i| m.verts[i as usize].style.to_bits())
                .collect::<BTreeSet<_>>()
        };
        if styles(mesh) != styles(proxy) {
            return Err(
                format!("Slot {slot} and its fallback must use the same material layers").into(),
            );
        }
        let [mean, p95, peak] = quality::surface_delta(mesh, proxy);
        let radius = mesh.bounds().1.len();
        // Reject accidental substitutions of unrelated levels or transforms.
        // This is a conservative input check, not a bound for unsampled points.
        if !(radius > 0. && peak.is_finite() && peak <= radius * 0.08) {
            return Err(format!("Slot {slot} and its fallback are misaligned").into());
        }
        eprintln!(
            "Slot {slot} root: {} triangles, {:.7} mean, {:.7} P95, {:.7} peak, {:.7} radius",
            proxy.indices.len() / 3,
            mean,
            p95,
            peak,
            radius
        );
        let error = if bounded {
            let error =
                quality::coverage::proxy_bound(mesh, proxy, (peak * 1.03).max(radius * 1.0e-4))?;
            // The input alignment check above is separate. A same-facing
            // witness can lie much farther away near a folded surface.
            eprintln!("Slot {slot} bounded root: {error:.7} local units");
            error
        } else {
            peak
        };
        // A shallow split avoids paying for several almost identical
        // levels of pinned seam corners. The child meshes remain exact.
        let leaf_triangles = (count - 1).min(65_536);
        build_graph_with_proxy(
            mesh,
            BuildOptions {
                leaf_triangles,
                weld: true,
            },
            proxy,
            error,
        )?
    } else if bounded {
        build_graph_bounded(
            mesh,
            BuildOptions {
                leaf_triangles: 4096,
                weld: true,
            },
            false,
        )?
    } else {
        let cook = if graph { build_graph } else { build_with };
        cook(
            mesh,
            BuildOptions {
                leaf_triangles: 4096,
                weld: true,
            },
        )?
    };
    let bytes = if page_codec {
        repack_pages(&bytes)?
    } else {
        bytes
    };
    let catalog = Catalog::parse(&bytes)?;
    let mut faces = HashMap::new();
    if let Some(proxy) = proxy {
        triangles(proxy, &mut faces, 1);
        triangles(&catalog.mesh(0, &bytes)?, &mut faces, -1);
        if catalog.nodes.len() != 3 || faces.values().any(|&count| count != 0) {
            return Err(format!("Slot {slot} changed its supplied fallback").into());
        }
        faces.clear();
    }
    triangles(mesh, &mut faces, 1);
    for (i, node) in catalog.nodes.iter().enumerate() {
        let page = catalog.mesh(i as u32, &bytes)?;
        if node.is_leaf() {
            triangles(&page, &mut faces, -1);
        }
    }
    if catalog.nodes.len() < 3 || faces.values().any(|&count| count != 0) {
        return Err(format!("Slot {slot} did not retain all textured triangles").into());
    }
    eprintln!(
        "Slot {slot}: {} triangles, {} pages, {} startup bytes, {} total bytes",
        catalog.source_triangles,
        catalog.nodes.len(),
        catalog.nodes[0].range().end,
        bytes.len()
    );
    fs::write(dir.join(format!("{slot}.scmesh")), bytes)?;
    Ok(())
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut args = args.as_slice();
    let (mut graph, mut page_codec, mut bounded) = (false, false, false);
    let mut proxies = BTreeMap::new();
    while let Some((flag, rest)) = args.split_first() {
        match flag.as_str() {
            "--graph" => graph = true,
            "--bounded" => {
                bounded = true;
                graph = true;
            }
            "--page-codec" => page_codec = true,
            "--proxy" => {
                let [slot, path, index, tail @ ..] = rest else {
                    return Err("Expected --proxy slot medium.scw mesh_index".into());
                };
                let mut medium = Level::decode(&fs::read(path)?)?;
                let index = index.parse::<usize>()?;
                if index >= medium.meshes.len()
                    || !medium.scene.actors.is_empty()
                    || !medium.scene.ground.strokes.is_empty()
                {
                    return Err("Invalid medium tier or mesh index".into());
                }
                if proxies
                    .insert(slot.parse::<usize>()?, medium.meshes.swap_remove(index))
                    .is_some()
                {
                    return Err("Duplicate fallback slot".into());
                }
                args = tail;
                continue;
            }
            _ => break,
        }
        args = rest;
    }
    let [input, output, first, slots @ ..] = args else {
        return Err(
            "Usage: instance_geometry [--graph | --bounded] [--page-codec] [--proxy slot medium.scw mesh] near.scw output_dir first_slot virtual_slot ..."
                .into(),
        );
    };
    let dir = Path::new(output);
    let first = first.parse::<usize>()?;
    let selected = slots
        .iter()
        .map(|x| x.parse())
        .collect::<std::result::Result<BTreeSet<usize>, _>>()?;
    let mut level = Level::decode(&fs::read(input)?)?;
    let end = first
        .checked_add(level.meshes.len())
        .ok_or("Invalid slot range")?;
    if selected.is_empty()
        || selected.len() != slots.len()
        || end > 256
        || selected.iter().any(|i| !(first..end).contains(i))
        || proxies
            .keys()
            .any(|slot| !graph || !selected.contains(slot))
        || !level.scene.actors.is_empty()
        || !level.scene.ground.strokes.is_empty()
    {
        return Err("Expected an unplaced detail tier and distinct slots within that tier".into());
    }
    fs::create_dir_all(dir)?;
    let mut start = first;
    for (i, mesh) in std::mem::take(&mut level.meshes).into_iter().enumerate() {
        let slot = i + first;
        let streamed = selected.contains(&slot);
        if streamed {
            archive(
                &mesh,
                slot,
                dir,
                graph,
                bounded,
                page_codec,
                proxies.get(&slot),
            )?;
        }
        level.meshes.push(mesh);
        let next = slot + 1;
        if next == end || selected.contains(&next) != streamed {
            fs::write(dir.join(format!("near_{start}.scw")), level.encode()?)?;
            level.meshes.clear();
            start = next;
        }
    }
    Ok(())
}
