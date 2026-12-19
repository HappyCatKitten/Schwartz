//! Split only representable, unlinked scenery. Cell addresses use actor
//! pivots. The archive derives its visibility bounds from actual geometry.
use super::{args::Options, pages::MeshInfo};
use schwartz::{
    level::Level,
    math::{Quat, ONE, V3},
    partition::{self, Budget, Catalog, Cell},
    scene::{self, kind, Actor},
};
use std::collections::{BTreeMap, BTreeSet};

pub enum Place {
    Base(&'static str),
    Cell {
        cell: u32,
        x: i32,
        z: i32,
        local: u32,
        proxy: Option<u32>,
    },
}
#[derive(Default)]
pub struct Layout {
    pub actors: BTreeMap<u32, Place>,
    pub cells: usize,
    pub directory: usize,
    pub details: u32,
    pub proxies: u32,
    pub archive: Vec<u8>,
}

struct Shape {
    center: V3,
    half: V3,
    triangles: usize,
}
impl Shape {
    fn valid(&self) -> bool {
        self.center.abs().max_component() <= 100000.
            && self.half.max_component() <= 100000.
            && self.half.max_component() > 0.
    }
}

// The asynchronous host can tick gravity while every cell still shows a
// noncolliding proxy. Keep fixed bodies below visible spawns and dynamic
// actors in the ordinary scene so a slow request can't drop them through
// their starting floor. Project nominal collider extents onto the XZ plane.
fn extent(a: &Actor) -> V3 {
    let half = a.size.max(ONE * 0.05) * 0.5;
    if a.shape == 2 || a.shape == 0 && matches!(a.kind, kind::SPHERE | kind::CHARGE) {
        return ONE * half.max_component();
    }
    let [x, y, z] = Quat::euler(a.rot).axes();
    let height = if matches!(a.kind, kind::FIR | kind::PYLON) {
        a.size.y
    } else {
        half.y
    };
    x.abs() * half.x + y.abs() * height + z.abs() * half.z
}

fn supports(scene: &scene::Scene) -> Vec<(V3, V3)> {
    let mut spans = Vec::new();
    let mut spawn = false;
    for a in scene.actors.iter().filter(|a| a.is_visible()) {
        if a.kind == kind::SPAWN {
            spans.push((a.pos, ONE));
            spawn = true;
        } else if a.body == scene::DYNAMIC {
            spans.push((a.pos, extent(a) + ONE * 0.1));
        }
    }
    // With no spawn marker the player starts at the scene camera.
    if !spawn
        && scene.settings[scene::field::FLY] == 0.
        && scene
            .actors
            .iter()
            .any(|a| a.action != scene::STILL || a.body == scene::DYNAMIC)
    {
        spans.push((scene.camera.pos, ONE));
    }
    spans
}

fn permanent(
    a: &Actor,
    o: &Options,
    linked: &BTreeSet<u32>,
    slots: &[MeshInfo],
    shapes: &[Shape],
    spans: &[(V3, V3)],
) -> Option<&'static str> {
    if o.pitch.is_none() {
        return Some("cells-off");
    }
    if o.keep.contains(&a.id) {
        return Some("requested");
    }
    if a.link != 0 || linked.contains(&a.id) {
        return Some("link");
    }
    if a.body == scene::DYNAMIC
        || a.action != scene::STILL
        || a.group != 0
        || matches!(
            a.kind,
            kind::SPAWN | kind::POINT | kind::WIND | kind::GATE | kind::LAMP | kind::CHARGE
        )
    {
        return Some("runtime");
    }
    if a.flags & !scene::NO_SHADOW != 0 {
        return Some("flags");
    }
    // SCPART deliberately omits fields idle scenery rarely uses. Keep a
    // customised record rather than replacing those values with defaults.
    let defaults = Actor::new(a.kind, a.pos);
    if a.mass != defaults.mass
        || a.speed != defaults.speed
        || a.amplitude != defaults.amplitude
        || a.phase != defaults.phase
        || a.axis != defaults.axis
    {
        return Some("metadata");
    }
    if let Some(slot) = a.kind.checked_sub(kind::CUSTOM) {
        let s = slot as usize;
        if slots[s].pages > 0 {
            return Some("paged-mesh");
        }
        if !shapes[s].valid() {
            return Some("mesh-bounds");
        }
    }
    if a.body == scene::FIXED && !spans.is_empty() {
        let half = extent(a);
        if spans.iter().any(|&(center, radius)| {
            let d = (a.pos - center).abs() - half - radius;
            d.x <= 0. && d.z <= 0.
        }) {
            return Some("startup-collision");
        }
    }
    None
}

// Keep built-ins, small meshes and streamed UVs intact. Use an oriented
// box for a large custom mesh if its dimensions and pivot are encodable.
fn proxy(mut a: Actor, shapes: &[Shape]) -> Actor {
    if let Some(slot) = a.kind.checked_sub(kind::CUSTOM) {
        let mesh = &shapes[slot as usize];
        let size = a.size * mesh.half * 2.;
        let pos = a.pos + Quat::euler(a.rot).rotate(a.size * mesh.center);
        if mesh.triangles > 128
            && a.mat.texture != scene::finish::STREAMED
            && size.max_component() <= 1000.
            && pos.abs().max_component() <= 1_000_000.
        {
            a.kind = kind::BOX;
            a.pos = pos;
            a.size = size.max(ONE * 0.005);
        }
    }
    a
}

fn verify(
    level: &Level,
    slots: &[MeshInfo],
    cells: &[Cell],
    archive: &[u8],
) -> Result<Catalog, String> {
    let cat = Catalog::parse(archive)?;
    cat.validate_level(level)?;
    if cat
        .custom_slots()
        .iter()
        .any(|&s| slots[s as usize].pages != 0)
    {
        return Err("A geometry slot is also used by a partition cell".into());
    }
    let b = Budget::default();
    for (id, info) in cat.cells().iter().enumerate() {
        if info.length > b.transfer_bytes
            || info.decoded_bytes() > b.bytes
            || info.actors > b.actors
        {
            return Err(format!("Cell ({},{}) exceeds the default streaming budget. Reduce --cells or keep more actors in the base level",info.x,info.z));
        }
        let decoded = cat.decode(id as u32, &archive[info.range()])?;
        let expected = &cells[id];
        if (info.x, info.z) != (expected.x, expected.z)
            || decoded
                .iter()
                .map(Actor::encode)
                .ne(expected.actors.iter().map(Actor::encode))
            || cat
                .proxies(id as u32)
                .map(|p| p.encode())
                .ne(expected.proxies.iter().map(Actor::encode))
        {
            return Err(format!("Partition round trip changed cell {id}"));
        }
    }
    Ok(cat)
}

pub fn split(level: &mut Level, o: &Options, slots: &[MeshInfo]) -> Result<Layout, String> {
    let shapes: Vec<_> = level
        .meshes
        .iter()
        .map(|m| {
            let (center, half) = m.bounds();
            Shape {
                center,
                half,
                triangles: m.indices.len() / 3,
            }
        })
        .collect();
    let spans = supports(&level.scene);
    let actors = &mut level.scene.actors;
    let linked = actors
        .iter()
        .filter(|a| a.link != 0)
        .map(|a| a.link)
        .collect();
    let mut result = Layout::default();
    if !o.keep.is_empty() {
        let known: BTreeSet<_> = actors.iter().map(|a| a.id).collect();
        if let Some(id) = o.keep.difference(&known).next() {
            return Err(format!("Unknown actor ID {id} in --keep"));
        }
    }
    for a in actors.iter() {
        if let Some(reason) = permanent(a, o, &linked, slots, &shapes, &spans) {
            result.actors.insert(a.id, Place::Base(reason));
        }
    }
    let Some(pitch) = o.pitch else {
        return Ok(result);
    };
    if result.actors.is_empty() {
        // Leave an initial draw in the base even on an all-static level.
        if let Some(first) = actors.iter().min_by_key(|a| a.id) {
            result.actors.insert(first.id, Place::Base("startup"));
        }
    }
    let coord = |p: f32| (f64::from(p) / f64::from(pitch) + 0.5).floor() as i32;
    let mut groups = BTreeMap::<(i32, i32), Vec<Actor>>::new();
    actors.retain(|a| {
        if result.actors.contains_key(&a.id) {
            return true;
        }
        groups
            .entry((coord(a.pos.z), coord(a.pos.x)))
            .or_default()
            .push(*a);
        false
    });
    if groups.is_empty() {
        return Ok(result);
    }

    // Row-major grid order and source-ID order match the runtime lookup
    // rules regardless of the order in which the source actors were saved.
    let mut cells = Vec::with_capacity(groups.len());
    for ((z, x), mut group) in groups {
        group.sort_unstable_by_key(|a| a.id);
        let mut cell = Cell::new(x, z);
        let mut ranked = Vec::with_capacity(group.len());
        for a in &group {
            let local = cell.push(Actor { id: 0, ..*a })?;
            let coarse = proxy(Actor { id: local, ..*a }, &shapes);
            let scale = if let Some(s) = a.kind.checked_sub(kind::CUSTOM) {
                a.size * shapes[s as usize].half * 2.
            } else {
                a.size
            };
            ranked.push((scale.len2(), coarse));
        }
        // Keep the 256 largest silhouettes in a crowded cell. Small items
        // still load in detail and retain their original edit mapping.
        ranked.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
        let mut proxies = vec![None; group.len()];
        for (_, a) in ranked.into_iter().take(256) {
            proxies[a.id as usize - 1] = Some(a.kind);
            cell.proxy(a)?;
        }
        for (i, a) in group.iter().enumerate() {
            result.actors.insert(
                a.id,
                Place::Cell {
                    cell: cells.len() as u32,
                    x,
                    z,
                    local: i as u32 + 1,
                    proxy: proxies[i],
                },
            );
        }
        cells.push(cell);
    }
    let archive = partition::cook_with_level(pitch, &cells, level)?;
    let cat = verify(level, slots, &cells, &archive)?;
    result.cells = cat.cells().len();
    result.directory = cat.directory_bytes;
    result.details = cat.actors;
    result.proxies = cat.proxies;
    result.archive = archive;
    Ok(result)
}
