use super::{
    accessor::Accessor,
    json::{self, Value},
    position, reserve, unit, Load, MAX_INDICES,
};
use crate::math::{Quat, M4, ONE, V3, ZERO};
use crate::mesh::{Mesh, Vertex};

#[cfg(feature = "animation")]
pub(super) mod animated;

pub(super) fn read(bytes: &[u8]) -> Load<Mesh> {
    let scene = parse(bytes)?;
    let mut output = Output::default();
    scene.flatten(&mut output)?;
    Ok(output.mesh)
}

fn parse(bytes: &[u8]) -> Load<Scene<'_>> {
    let (metadata, binary) = chunks(bytes)?;
    let root = json::parse(metadata)?;
    let asset = root.required("asset")?;
    if asset.required("version")?.text()? != "2.0"
        || asset
            .get("minVersion")?
            .map(Value::text)
            .transpose()?
            .is_some_and(|s| s != "2.0")
    {
        return Err("expected a glTF 2.0 asset".into());
    }
    if let Some(ext) = root.items("extensionsRequired")?.first() {
        let name: String = ext.text()?.chars().take(80).collect();
        return Err(format!(
            "unsupported required extension {name}, export core glTF 2.0"
        ));
    }
    let buffers = root.required("buffers")?.array()?;
    if buffers.len() != 1 || buffers[0].get("uri")?.is_some() {
        return Err("expected one embedded geometry buffer, no external URIs".into());
    }
    let size = buffers[0].required("byteLength")?.index()?;
    if size == 0 || size > binary.len() || binary.len() - size > 3 {
        return Err("declared buffer does not match BIN chunk".into());
    }
    Ok(Scene {
        root,
        bin: &binary[..size],
    })
}

fn word(bytes: &mut &[u8]) -> Load<usize> {
    let (b, tail) = bytes.split_at_checked(4).ok_or("truncated GLB header")?;
    *bytes = tail;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn chunk<'a>(bytes: &mut &'a [u8]) -> Load<(usize, &'a [u8])> {
    let size = word(bytes)?;
    let tag = word(bytes)?;
    if size % 4 != 0 {
        return Err("chunk length must be a multiple of four".into());
    }
    let (data, tail) = bytes.split_at_checked(size).ok_or("truncated GLB chunk")?;
    *bytes = tail;
    Ok((tag, data))
}

fn chunks(bytes: &[u8]) -> Load<(&[u8], &[u8])> {
    const JSON: usize = u32::from_le_bytes(*b"JSON") as usize;
    const BIN: usize = u32::from_le_bytes(*b"BIN\0") as usize;
    let mut rest = bytes.strip_prefix(b"glTF").ok_or("missing glTF magic")?;
    if word(&mut rest)? != 2 || word(&mut rest)? != bytes.len() {
        return Err("expected GLB version 2 and exact file length".into());
    }
    let (first, metadata) = chunk(&mut rest)?;
    if first != JSON {
        return Err("expected JSON as first chunk".into());
    }
    if rest.is_empty() {
        return Err("missing BIN chunk".into());
    }
    let (second, binary) = chunk(&mut rest)?;
    if second != BIN {
        return Err("expected BIN as second chunk".into());
    }
    while !rest.is_empty() {
        if matches!(chunk(&mut rest)?.0, JSON | BIN) {
            return Err("duplicate JSON or BIN chunk".into());
        }
    }
    Ok((metadata, binary))
}

struct Scene<'a> {
    root: Value,
    bin: &'a [u8],
}

#[derive(Default)]
struct Output {
    mesh: Mesh,
    // Charge even discarded degenerate triangles against the decoding budget.
    corners: usize,
}

impl Scene<'_> {
    fn flatten(&self, out: &mut Output) -> Load<()> {
        let root = &self.root;
        let nodes = root.items("nodes")?;
        let mut stack = Vec::new();
        let explicit = root.get("scene")?.is_some() || root.get("scenes")?.is_some();
        if explicit {
            let selected = root.item("scenes", root.index_or("scene", 0)?)?;
            for id in selected.items("nodes")?.iter().rev() {
                stack.push((id.index()?, M4::IDENTITY));
            }
        } else if nodes.is_empty() {
            // A geometry-only document has no scene graph.
            for id in 0..root.required("meshes")?.array()?.len() {
                self.mesh(id, M4::IDENTITY, out)?;
            }
        } else {
            // With nodes but no scenes, infer roots without duplicating children.
            let mut child = vec![false; nodes.len()];
            for node in nodes {
                for id in node.items("children")? {
                    *child.get_mut(id.index()?).ok_or("invalid child node")? = true;
                }
            }
            for (id, is_child) in child.into_iter().enumerate().rev() {
                if !is_child {
                    stack.push((id, M4::IDENTITY));
                }
            }
        }

        // Iterative traversal keeps the wasm stack independent of graph depth.
        let mut seen = vec![false; nodes.len()];
        while let Some((id, parent)) = stack.pop() {
            let node = nodes
                .get(id)
                .ok_or_else(|| format!("node {id} out of range"))?;
            if seen[id] {
                return Err(format!("cycle or repeated node {id}"));
            }
            seen[id] = true;
            if node.get("skin")?.is_some() {
                return Err("skinned mesh, export a static pose".into());
            }
            if let Some(ext) = node.get("extensions")? {
                if ext.get("EXT_mesh_gpu_instancing")?.is_some() {
                    return Err("expand GPU instances before export".into());
                }
            }
            let world = parent * local(node).map_err(|why| format!("node {id}: {why}"))?;
            if !world.0.iter().all(|n| n.is_finite()) {
                return Err(format!("non-finite transform at node {id}"));
            }
            if let Some(mesh) = node.get("mesh")? {
                self.mesh(mesh.index()?, world, out)?;
            }
            for child in node.items("children")?.iter().rev() {
                stack.push((child.index()?, world));
            }
        }
        if !explicit && seen.contains(&false) {
            return Err("cycle in node hierarchy".into());
        }
        Ok(())
    }

    fn mesh(&self, id: usize, world: M4, out: &mut Output) -> Load<()> {
        let mesh = self.root.item("meshes", id)?;
        let transform = Transform::new(world)?;
        let primitives = mesh.required("primitives")?.array()?;
        if primitives.is_empty() {
            return Err(format!("mesh {id} has no primitives"));
        }
        for (i, primitive) in primitives.iter().enumerate() {
            self.primitive(primitive)
                .and_then(|p| p.emit(&transform, out))
                .map_err(|why| format!("mesh {id} primitive {i}: {why}"))?;
        }
        Ok(())
    }

    fn primitive(&self, primitive: &Value) -> Load<Primitive<'_>> {
        if let Some(ext) = primitive.get("extensions")? {
            if ext.get("KHR_draco_mesh_compression")?.is_some() {
                return Err(
                    "Draco compression is unsupported, export uncompressed geometry".into(),
                );
            }
        }
        let attrs = primitive.required("attributes")?;
        let stream = |object: &Value, name: &str| {
            object
                .get(name)?
                .map(|value| Accessor::new(&self.root, self.bin, value.index()?, name))
                .transpose()
        };
        let points = stream(attrs, "POSITION")?.ok_or("missing POSITION")?;
        if points.count < 3 {
            return Err("a triangle needs at least three positions".into());
        }
        let normals = stream(attrs, "NORMAL")?;
        let uv = stream(attrs, "TEXCOORD_0")?;
        let colors = stream(attrs, "COLOR_0")?;
        for attr in [normals, uv, colors].into_iter().flatten() {
            if attr.count != points.count {
                return Err("vertex attribute counts disagree".into());
            }
        }
        let mut tint = ONE;
        if let Some(id) = primitive.get("material")? {
            let material = self.root.item("materials", id.index()?)?;
            if let Some(pbr) = material.get("pbrMetallicRoughness")? {
                if let Some(factor) = pbr.get("baseColorFactor")? {
                    tint = rgb(factor.numbers()?)?;
                }
            }
        }
        Ok(Primitive {
            points,
            normals,
            uv,
            colors,
            tint,
            indices: stream(primitive, "indices")?,
            mode: primitive.index_or("mode", 4)?,
        })
    }
}

fn local(node: &Value) -> Load<M4> {
    let translation = node.get("translation")?;
    let rotation = node.get("rotation")?;
    let scale = node.get("scale")?;
    if let Some(matrix) = node.get("matrix")? {
        if translation.is_some() || rotation.is_some() || scale.is_some() {
            return Err("cannot combine a matrix and TRS".into());
        }
        let matrix = M4(matrix.numbers()?);
        if matrix.row(3) != [0., 0., 0., 1.] {
            return Err("expected an affine matrix".into());
        }
        return Ok(matrix);
    }
    let t = translation.map_or(Ok([0.; 3]), Value::numbers)?;
    let s = scale.map_or(Ok([1.; 3]), Value::numbers)?;
    let r = rotation.map_or(Ok([0., 0., 0., 1.]), Value::numbers)?;
    let xyz = V3::from(&r);
    let len = (xyz.len2() + r[3] * r[3]).sqrt();
    if len == 0. || !len.is_finite() {
        return Err("invalid rotation quaternion".into());
    }
    let q = Quat {
        xyz: xyz / len,
        w: r[3] / len,
    };
    Ok(M4::trs(V3::from(&t), q, V3::from(&s)))
}

struct Transform {
    world: M4,
    normal: M4,
    mirrored: bool,
}

impl Transform {
    fn new(world: M4) -> Load<Self> {
        let (x, y, z) = (world.column(0), world.column(1), world.column(2));
        let det = x.dot(y.cross(z));
        if !det.is_finite() || det == 0. {
            return Err("singular or out-of-range mesh transform".into());
        }
        // The inverse transpose is the cofactor matrix divided by det. Only
        // its sign survives normalization. A reflection also reverses winding.
        let sign = det.signum();
        let normal = M4::basis(
            y.cross(z) * sign,
            z.cross(x) * sign,
            x.cross(y) * sign,
            ZERO,
        );
        Ok(Self {
            world,
            normal,
            mirrored: det < 0.,
        })
    }
}

fn rgb(channels: [f32; 4]) -> Load<V3> {
    if !channels.iter().all(|x| (0.0..=1.0).contains(x)) {
        return Err("color channel outside [0,1]".into());
    }
    Ok(V3::from(&channels))
}

struct Primitive<'a> {
    points: Accessor<'a>,
    normals: Option<Accessor<'a>>,
    uv: Option<Accessor<'a>>,
    colors: Option<Accessor<'a>>,
    indices: Option<Accessor<'a>>,
    tint: V3,
    mode: usize,
}

impl Primitive<'_> {
    fn vertex(&self, i: usize, transform: &Transform) -> Load<Vertex> {
        let p = position(transform.world.transform(V3::from(&self.points.values(i)?)))?;
        let n = match self.normals {
            Some(data) => unit(transform.normal.vector(V3::from(&data.values(i)?)))?,
            None => ZERO,
        };
        let uv = self.uv.map_or(Ok([0.; 4]), |data| data.values(i))?;
        let color = self.colors.map_or(Ok(ONE), |data| rgb(data.values(i)?))?;
        Ok(Vertex {
            p,
            n,
            uv: [uv[0], uv[1]],
            tint: color * self.tint,
            style: 0.,
        })
    }

    fn emit(&self, transform: &Transform, out: &mut Output) -> Load<()> {
        self.emit_indexed(transform, out, |_| Ok(()))
    }

    fn emit_indexed(
        &self,
        transform: &Transform,
        out: &mut Output,
        mut source_vertex: impl FnMut(usize) -> Load<()>,
    ) -> Load<()> {
        let count = self
            .indices
            .map_or(self.points.count, |stream| stream.count);
        let triangles = match self.mode {
            4 if count.is_multiple_of(3) => count / 3,
            5 | 6 if count >= 3 => count - 2,
            4..=6 => return Err("invalid triangle count".into()),
            _ => {
                return Err(
                    "only triangles, triangle strips and triangle fans are supported".into(),
                )
            }
        };
        out.corners += triangles * 3;
        if out.corners > MAX_INDICES {
            return Err("triangle budget exceeded".into());
        }
        let mesh = &mut out.mesh;
        let base = mesh.verts.len() as u32;
        let share_vertices = self.normals.is_some();
        let vertices = if share_vertices {
            self.points.count
        } else {
            triangles * 3
        };
        reserve(mesh, vertices, triangles * 3)?;
        if share_vertices {
            for i in 0..self.points.count {
                mesh.verts.push(self.vertex(i, transform)?);
                source_vertex(i)?;
            }
        }
        for t in 0..triangles {
            let mut ids = match self.mode {
                5 if t % 2 == 1 => [t + 1, t, t + 2],
                5 => [t, t + 1, t + 2],
                6 => [0, t + 1, t + 2],
                _ => [t * 3, t * 3 + 1, t * 3 + 2],
            };
            if transform.mirrored {
                ids.swap(1, 2);
            }
            if let Some(stream) = self.indices {
                ids = ids.map(|i| stream.index(i));
                if ids.iter().any(|&i| i >= self.points.count) {
                    return Err("triangle index out of range".into());
                }
            }
            let [a, b, c] = ids;
            if share_vertices {
                mesh.tri(base + a as u32, base + b as u32, base + c as u32);
            } else {
                // glTF specifies flat shading when the NORMAL stream is absent.
                let face = [
                    self.vertex(a, transform)?,
                    self.vertex(b, transform)?,
                    self.vertex(c, transform)?,
                ];
                let cross = (face[1].p - face[0].p).cross(face[2].p - face[0].p);
                if cross == ZERO {
                    continue;
                }
                let n = unit(cross)?;
                for id in ids {
                    source_vertex(id)?;
                }
                let start = mesh.verts.len() as u32;
                mesh.verts.extend(face.map(|vertex| Vertex { n, ..vertex }));
                mesh.tri(start, start + 1, start + 2);
            }
        }
        Ok(())
    }
}
