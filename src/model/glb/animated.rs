//! Assemble the selected GLB hierarchy and map vertex palettes to the
//! engine's parent-first joint order. Imported clips keep independent clocks.
use super::{local, parse, Accessor, Load, Output, Scene, Transform as VertexTransform, Value};
use crate::{
    animation::{Clip, Skeleton, Skin, Transform, Weights},
    math::{Quat, M4, V3},
    model::MAX_INPUT_BYTES,
};
use std::collections::{BTreeMap, BTreeSet};

mod channels;

const MAX_NODES: usize = 4096;
const MAX_PALETTE: usize = 65536;

/// A single animated mesh with a shared rig. Each public clip is immediately
/// compatible with `rig.pose()`. Imported clips initially use Playback::Once.
pub struct AnimatedModel {
    pub rig: Skeleton,
    pub skin: Skin,
    pub clips: Vec<Clip>,
    pub clip_names: Vec<String>,
    /// Parallel to the rig's joint indices. Includes helper and prop nodes.
    pub joint_names: Vec<String>,
    /// GLB node index for every joint, in the same order as joint_names.
    pub source_nodes: Vec<usize>,
}

impl AnimatedModel {
    /// Resolve a source node to its transform joint. Palette aliases follow
    /// the transform joint and therefore never hide it.
    pub fn joint_for_node(&self, node: usize) -> Option<usize> {
        self.source_nodes.iter().position(|&n| n == node)
    }

    pub fn find_joint(&self, name: &str) -> Option<usize> {
        self.joint_names.iter().position(|s| s == name)
    }

    pub fn find_clip(&self, name: &str) -> Option<&Clip> {
        self.clip_names
            .iter()
            .position(|s| s == name)
            .and_then(|i| self.clips.get(i))
    }
}

/// Import transforms, skinning, rigid attachments and named animation clips
/// from the selected scene of a self-contained glTF 2.0 binary.
pub fn from_animated_glb(bytes: &[u8]) -> Result<AnimatedModel, String> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err("GLB exceeds 64 MiB".into());
    }
    parse(bytes)
        .and_then(|scene| load(&scene))
        .map_err(|why| format!("animated GLB: {why}"))
}

fn name(item: &Value) -> Load<String> {
    let name = item.get("name")?.map_or(Ok(""), Value::text)?;
    if name.len() > 4096 {
        return Err("node or clip name exceeds 4096 bytes".into());
    }
    Ok(name.to_owned())
}

fn trs(node: &Value) -> Load<Transform> {
    if node.get("matrix")?.is_none() {
        let t = node
            .get("translation")?
            .map_or(Ok([0.; 3]), Value::numbers)?;
        let q = node
            .get("rotation")?
            .map_or(Ok([0., 0., 0., 1.]), Value::numbers)?;
        let s = node.get("scale")?.map_or(Ok([1.; 3]), Value::numbers)?;
        return Ok(Transform {
            translation: V3::from(&t),
            rotation: Quat {
                xyz: V3::from(&q),
                w: q[3],
            },
            scale: V3::from(&s),
        });
    }
    Transform::from_matrix(local(node)?)
}

struct Hierarchy {
    joints: Vec<(Option<usize>, Transform)>,
    names: Vec<String>,
    source: Vec<usize>,
    remap: Vec<Option<usize>>,
    inverse: Vec<Option<M4>>,
    tree: Vec<usize>,
}

impl Hierarchy {
    fn new(root: &Value) -> Load<Self> {
        let nodes = root.required("nodes")?.array()?;
        if nodes.is_empty() || nodes.len() > MAX_NODES {
            return Err("animated scene must have 1..4096 nodes".into());
        }
        let mut h = Self {
            joints: Vec::new(),
            names: Vec::new(),
            source: Vec::new(),
            remap: vec![None; nodes.len()],
            inverse: Vec::new(),
            tree: Vec::new(),
        };
        let explicit = root.get("scene")?.is_some() || root.get("scenes")?.is_some();
        let mut stack = Vec::new();
        if explicit {
            let scene = root.item("scenes", root.index_or("scene", 0)?)?;
            for node in scene.items("nodes")?.iter().rev() {
                stack.push((node.index()?, None));
            }
        } else {
            let mut child = vec![false; nodes.len()];
            for node in nodes {
                for id in node.items("children")? {
                    *child.get_mut(id.index()?).ok_or("missing child node")? = true;
                }
            }
            for (id, &is_child) in child.iter().enumerate().rev() {
                if !is_child {
                    stack.push((id, None));
                }
            }
        }
        while let Some((id, parent)) = stack.pop() {
            let node = nodes.get(id).ok_or("invalid node ID")?;
            let index = h.joints.len();
            if h.remap[id].replace(index).is_some() {
                return Err("cycle or repeated node".into());
            }
            if let Some(ext) = node.get("extensions")? {
                if ext.get("EXT_mesh_gpu_instancing")?.is_some() {
                    return Err("expand GPU instances before importing a skin".into());
                }
            }
            if node.get("skin")?.is_some() && node.get("mesh")?.is_none() {
                return Err("a skin needs a mesh node".into());
            }
            let tr = trs(node).map_err(|why| format!("node {id}: {why}"))?;
            h.joints.push((parent, tr));
            h.tree.push(parent.map_or(index, |p| h.tree[p]));
            h.names.push(name(node)?);
            h.source.push(id);
            h.inverse.push(None);
            for child in node.items("children")?.iter().rev() {
                stack.push((child.index()?, Some(index)));
            }
        }
        if !explicit && h.remap.contains(&None) {
            return Err("cycle in scene".into());
        }
        Ok(h)
    }

    fn joint(&self, source: usize) -> Load<usize> {
        self.remap
            .get(source)
            .copied()
            .flatten()
            .ok_or_else(|| format!("joint {source} outside the selected scene"))
    }

    fn descendant(&self, mut child: usize, parent: usize) -> bool {
        while child != parent {
            let Some(up) = self.joints[child].0 else {
                return false;
            };
            child = up;
        }
        true
    }

    fn bind(&mut self, j: usize, inverse: M4) -> Load<u16> {
        if self.inverse[j].is_none_or(|m| m == inverse) {
            self.inverse[j] = Some(inverse);
            return Ok(j as u16);
        }
        // Separate skins can reuse the same node with different inverse
        // binds. An identity child reuses the animated global transform.
        if self.joints.len() >= MAX_NODES {
            return Err("too many skin bindings".into());
        }
        let alias = self.joints.len();
        self.joints.push((Some(j), Transform::default()));
        self.names.push(String::new());
        self.source.push(self.source[j]);
        self.inverse.push(Some(inverse));
        Ok(alias as u16)
    }

    fn palette(&mut self, scene: &Scene<'_>, id: usize, budget: &mut usize) -> Load<Vec<u16>> {
        let skin = scene.root.item("skins", id)?;
        let joints = skin.required("joints")?.array()?;
        if joints.is_empty() || joints.len() > MAX_NODES || joints.len() > *budget {
            return Err("invalid or oversized skin palette".into());
        }
        *budget -= joints.len();
        let root = skin
            .get("skeleton")?
            .map(|n| self.joint(n.index()?))
            .transpose()?;
        let matrices = skin
            .get("inverseBindMatrices")?
            .map(|n| Accessor::new(&scene.root, scene.bin, n.index()?, "inverseBindMatrices"))
            .transpose()?;
        if matrices.is_some_and(|m| m.count < joints.len()) {
            return Err("missing inverse bind matrices".into());
        }
        let mut palette = Vec::with_capacity(joints.len());
        let mut seen = BTreeSet::new();
        let mut tree = None;
        for (i, node) in joints.iter().enumerate() {
            let j = self.joint(node.index()?)?;
            if !seen.insert(j) {
                return Err("duplicate joint in skin".into());
            }
            if tree
                .replace(self.tree[j])
                .is_some_and(|old| old != self.tree[j])
                || root.is_some_and(|base| !self.descendant(j, base))
            {
                return Err("skin joints require a common root".into());
            }
            let inverse = matrices.map_or(M4::IDENTITY, |m| m.matrix(i));
            palette.push(self.bind(j, inverse)?);
        }
        Ok(palette)
    }
}

fn emit_mesh(
    scene: &Scene<'_>,
    index: usize,
    palette: Option<&[u16]>,
    rigid: u16,
    out: &mut Output,
    weights: &mut Vec<Weights>,
) -> Load<()> {
    let mesh = scene.root.item("meshes", index)?;
    let primitives = mesh.required("primitives")?.array()?;
    if primitives.is_empty() {
        return Err("empty mesh".into());
    }
    let identity = VertexTransform::new(M4::IDENTITY)?;
    for item in primitives {
        if !item.items("targets")?.is_empty() {
            return Err("morph targets are unsupported".into());
        }
        let primitive = scene.primitive(item)?;
        let attrs = item.required("attributes")?;
        if let Some(palette) = palette {
            if attrs.get("JOINTS_1")?.is_some() || attrs.get("WEIGHTS_1")?.is_some() {
                return Err("export up to four skin influences per vertex".into());
            }
            let read = |name: &str| {
                Accessor::new(&scene.root, scene.bin, attrs.required(name)?.index()?, name)
            };
            let joints = read("JOINTS_0")?;
            let values = read("WEIGHTS_0")?;
            if joints.count != primitive.points.count || values.count != primitive.points.count {
                return Err("skin attribute counts disagree".into());
            }
            // source_vertex runs for every emitted vertex. This includes
            // split corners when the source has no normal attribute.
            primitive.emit_indexed(&identity, out, |i| {
                let mut mapped = [0; 4];
                for (j, id) in joints.joints(i).into_iter().enumerate() {
                    mapped[j] = *palette.get(id).ok_or("palette index out of range")?;
                }
                weights.push(Weights {
                    joints: mapped,
                    values: values.values(i)?,
                });
                Ok(())
            })?;
        } else {
            primitive.emit(&identity, out)?;
            weights.resize(out.mesh.verts.len(), Weights::rigid(rigid));
        }
    }
    Ok(())
}

fn load(scene: &Scene<'_>) -> Load<AnimatedModel> {
    let mut hierarchy = Hierarchy::new(&scene.root)?;
    let mut out = Output::default();
    let mut weights = Vec::new();
    let mut palettes = BTreeMap::new();
    let mut budget = MAX_PALETTE;
    for joint in 0..hierarchy.source.len() {
        let node = scene.root.item("nodes", hierarchy.source[joint])?;
        let Some(mesh) = node.get("mesh")? else {
            continue;
        };
        let mut rigid = 0;
        let palette = if let Some(skin) = node.get("skin")? {
            let id = skin.index()?;
            if let std::collections::btree_map::Entry::Vacant(slot) = palettes.entry(id) {
                slot.insert(hierarchy.palette(scene, id, &mut budget)?);
            }
            Some(palettes[&id].as_slice())
        } else {
            rigid = hierarchy.bind(joint, M4::IDENTITY)?;
            None
        };
        emit_mesh(scene, mesh.index()?, palette, rigid, &mut out, &mut weights)?;
    }
    if out.mesh.indices.is_empty() {
        return Err("scene has no triangles".into());
    }
    let mut rig = Skeleton::new(hierarchy.joints)?;
    let matrices = hierarchy
        .inverse
        .into_iter()
        .map(|m| m.unwrap_or(M4::IDENTITY))
        .collect::<Vec<_>>();
    rig.import_binds(&matrices)?;
    let mut skin = rig.bind(out.mesh, weights)?;
    skin.deform(&mut rig.pose())?;
    let (clips, clip_names) = channels::animations(scene, &rig, &hierarchy.remap)?;
    Ok(AnimatedModel {
        rig,
        skin,
        clips,
        clip_names,
        joint_names: hierarchy.names,
        source_nodes: hierarchy.source,
    })
}

#[cfg(test)]
mod tests;
