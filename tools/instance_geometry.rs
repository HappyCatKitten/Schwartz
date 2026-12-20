//! Split a SCWORLD near tier at virtual-slot boundaries. All retained ranges
//! remain ordinary SCWORLD levels. Selected slots also get a lossless SCMESH.
//! See examples/showcase/geometry.py for the packager.
use schwartz::{
    cluster::{build_graph, build_with, repack_pages, BuildOptions, Catalog},
    level::Level,
    mesh::{Mesh, Vertex},
};
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;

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

fn archive(mesh: &Mesh, slot: usize, dir: &Path, graph: bool, page_codec: bool) -> Result<()> {
    // Instanced landscapes reserve the second UV for wind and cable width.
    // Culling a deformed mesh would require correspondingly enlarged bounds.
    if mesh
        .verts
        .iter()
        .any(|a| a.style < 32. || a.style.fract() != 0. || a.tint.x != 0. || a.tint.y != 0.)
    {
        return Err(format!("Slot {slot} is not a rigid UV landscape mesh").into());
    }
    let cook = if graph { build_graph } else { build_with };
    let bytes = cook(
        mesh,
        BuildOptions {
            // These scans contain many UV seams. Larger independent pages
            // reduce boundary overhead and the number of HTTP requests.
            leaf_triangles: 4096,
            weld: true,
        },
    )?;
    let bytes = if page_codec {
        repack_pages(&bytes)?
    } else {
        bytes
    };
    let catalog = Catalog::parse(&bytes)?;
    let mut faces = HashMap::new();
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
    let (mut graph, mut page_codec) = (false, false);
    while let Some((flag, rest)) = args.split_first() {
        match flag.as_str() {
            "--graph" => graph = true,
            "--page-codec" => page_codec = true,
            _ => break,
        }
        args = rest;
    }
    let [input, output, first, slots @ ..] = args else {
        return Err(
            "Usage: instance_geometry [--graph] [--page-codec] near.scw output_dir first_slot virtual_slot ..."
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
            archive(&mesh, slot, dir, graph, page_codec)?;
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
