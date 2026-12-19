//! Resolve slots before splitting actors. Each selected slot stays solely in
//! the permanent scene, replacing its full mesh with the decoded root page.
use super::args::{Options, Pages};
use schwartz::{
    cluster::{self, BuildOptions, Catalog, ROOT},
    level::Level,
    scene::kind::CUSTOM,
};
use std::collections::BTreeSet;

pub struct MeshInfo {
    pub slot: u32,
    pub source: usize,
    pub base: usize,
    pub pages: usize,
    pub bytes: usize,
    pub initial: usize,
}
impl MeshInfo {
    pub fn file(&self) -> String {
        format!("slot-{:03}.scmesh", self.slot)
    }
}

pub fn prepare(
    level: &mut Level,
    options: &Options,
    mut emit: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<Vec<MeshInfo>, String> {
    let used: BTreeSet<_> = level
        .scene
        .actors
        .iter()
        .filter_map(|a| a.kind.checked_sub(CUSTOM))
        .collect();
    if let Pages::Slots(requested) = &options.pages {
        if let Some(slot) = requested.difference(&used).next() {
            return Err(format!("No actor uses custom mesh slot {slot}"));
        }
    }
    let cfg = BuildOptions {
        leaf_triangles: options.leaf,
        weld: true,
    };
    let mut result = Vec::new();
    let mut root_bytes = 0;
    let mut largest_child = 0;
    for (i, mesh) in level.meshes.iter_mut().enumerate() {
        let slot = i as u32;
        let source = mesh.indices.len() / 3;
        let mut info = MeshInfo {
            slot,
            source,
            base: source,
            pages: 0,
            bytes: 0,
            initial: 0,
        };
        let selected = used.contains(&slot)
            && match &options.pages {
                Pages::None => false,
                Pages::Auto => source > options.leaf as usize,
                Pages::All => true,
                Pages::Slots(ids) => ids.contains(&slot),
            };
        if selected {
            let why = |e: cluster::Error| format!("Geometry slot {slot}: {e}");
            let bytes = if options.compact {
                cluster::build_compact(mesh, cfg)
            } else {
                cluster::build_with(mesh, cfg)
            }
            .map_err(why)?;
            let catalog = Catalog::parse(&bytes).map_err(why)?;
            if catalog.file_len != bytes.len() || catalog.source_triangles as usize != source {
                return Err(format!("Geometry slot {slot} changed source counts"));
            }
            // The archive reader checks each range and payload checksum on
            // demand. Exercise every one now before shipping any bytes.
            let mut leaves = 0;
            for (id, page) in catalog.nodes.iter().enumerate() {
                if page.length > 12 * 1024 * 1024 {
                    return Err(format!(
                        "Geometry slot {slot} page {id} exceeds the 12 MiB host limit"
                    ));
                }
                let decoded = catalog.mesh(id as u32, &bytes).map_err(why)?;
                if page.is_leaf() {
                    leaves += decoded.indices.len() / 3;
                }
                if id == ROOT as usize {
                    info.base = decoded.indices.len() / 3;
                    info.initial = page.range().end;
                    root_bytes += page.gpu_bytes();
                    *mesh = decoded;
                } else {
                    largest_child = largest_child.max(page.gpu_bytes());
                }
            }
            if leaves != source {
                return Err(format!("Geometry slot {slot} lost leaf triangles"));
            }
            // The stock player installs all roots before accepting user
            // controls. Reject a set too large to mount with its initial cap.
            if root_bytes + largest_child > 32 * 1024 * 1024 {
                return Err("Virtual roots and the largest child exceed the 32 MiB starting budget. Select fewer slots or a smaller --leaf".into());
            }
            info.pages = catalog.nodes.len();
            info.bytes = bytes.len();
            emit(&info.file(), &bytes)?;
        }
        result.push(info);
    }
    Ok(result)
}
