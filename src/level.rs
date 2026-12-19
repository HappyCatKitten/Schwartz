//! Editor-free game levels. An .scw contains one procedural starting world,
//! a camera, actors, optional terrain strokes, and indexed mesh assets.
//! The binary layout is versioned, little-endian and shared by both hosts.
#[cfg(feature = "renderer")]
use crate::engine::Engine;
use crate::math::*;
use crate::mesh::{Mesh, Vertex};
use crate::scene::{kind::CUSTOM, *};
use crate::terrain::{Ground, Stroke};
use std::collections::BTreeSet;

const MAGIC: &[u8; 8] = b"SCWORLD\x01";
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_VERTICES: usize = 1_000_000;
const MAX_INDICES: usize = 6_000_000;
const MAX_STROKES: usize = 2048;
const MAX_MODELS: usize = 256;

pub struct Level {
    pub scene: Scene,
    pub meshes: Vec<Mesh>,
}
impl Level {
    pub fn new(terrain: u32, seed: u16) -> Self {
        Self {
            scene: Scene::blank(terrain, seed),
            meshes: vec![],
        }
    }
    /// Returns the kind to pass to Actor::new. Multiple actors can instance
    /// the same uploaded geometry without duplicating mesh data.
    pub fn register(&mut self, mesh: Mesh) -> Result<u32, String> {
        if self.meshes.len() >= MAX_MODELS {
            return Err("Mesh slot limit reached".into());
        }
        validate_mesh(&mesh)?;
        let kind = CUSTOM + self.meshes.len() as u32;
        self.meshes.push(mesh);
        Ok(kind)
    }
    /// Construct a lit runtime scene around the original model. The raw
    /// importer preserves model units. Only this demonstration normalizes it.
    pub fn showcase(mut mesh: Mesh) -> Result<Self, String> {
        let (center, extents) = mesh.bounds();
        let size = extents.max_component();
        if !size.is_finite() || size < 1.0e-8 {
            return Err("Model has no measurable bounds".into());
        }
        let mut level = Self::new(crate::terrain::STAGE, 0);
        let scale = 1.86 / size;
        for v in &mut mesh.verts {
            v.p = (v.p - center) * scale;
        }
        let y = extents.y * scale;
        let kind = level.register(mesh)?;
        let mut actor = Actor::new(kind, Y * (y + 0.03));
        actor.mat.color = ONE;
        actor.mat.rough = 0.56;
        actor.body = GHOST;
        level.scene.spawn(actor)?;
        let target = Y * y;
        let offset = v(3.65, 1.98, 5.55);
        let distance = offset
            .len()
            .max(1.12 * extents.len() * scale / 23_f32.to_radians().sin());
        let eye = target + offset.norm() * distance;
        level.scene.camera = Camera::new(eye, target, 46.);
        level.scene.settings[field::FLY] = 1.;
        Ok(level)
    }
    #[cfg(feature = "renderer")]
    pub fn load_into(self, engine: &mut Engine) {
        engine.load(self.scene);
        for (i, m) in self.meshes.iter().enumerate() {
            engine.renderer.visibility.custom(CUSTOM + i as u32, m);
            #[cfg(feature = "radiance")]
            engine.renderer.radiance.custom(CUSTOM + i as u32, m);
        }
        engine.renderer.invalidate();
    }
    /// Use a fresh graphics context when constructing an engine.
    #[cfg(feature = "renderer")]
    pub fn into_engine(self) -> Engine {
        let mut engine = Engine::new(self.scene);
        for (i, m) in self.meshes.iter().enumerate() {
            engine.renderer.visibility.custom(CUSTOM + i as u32, m);
            #[cfg(feature = "radiance")]
            engine.renderer.radiance.custom(CUSTOM + i as u32, m);
        }
        engine
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let s = &self.scene;
        if s.actors.len() > MAX_ACTORS
            || self.meshes.len() > MAX_MODELS
            || s.ground.strokes.len() > MAX_STROKES
        {
            return Err("Level exceeds collection limits".into());
        }
        if s.ground.kind != s.settings[field::TERRAIN] as u32
            || s.ground.seed != s.settings[field::SEED] as u32
        {
            return Err("Terrain kind or seed differs from the scene descriptor".into());
        }
        validate_settings(&s.settings)?;
        validate_actors(&s.actors, self.meshes.len())?;
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        for n in [s.actors.len(), s.ground.strokes.len(), self.meshes.len()] {
            out.extend_from_slice(&(n as u32).to_le_bytes());
        }
        write_values(&mut out, &s.settings)?;
        write_values(&mut out, &s.camera.encode())?;
        for actor in &s.actors {
            write_values(&mut out, &actor.encode())?;
        }
        for stroke in &s.ground.strokes {
            write_values(
                &mut out,
                &[
                    stroke.x,
                    stroke.z,
                    stroke.radius,
                    stroke.amount,
                    stroke.operation as f32,
                    stroke.target,
                ],
            )?;
        }
        for mesh in &self.meshes {
            validate_mesh(mesh)?;
            let n = mesh.verts.len();
            let m = mesh.indices.len();
            if out.len() + 8 + 48 * n + 4 * m > MAX_BYTES {
                return Err("Encoded level exceeds 64 MiB".into());
            }
            out.extend_from_slice(&(n as u32).to_le_bytes());
            out.extend_from_slice(&(m as u32).to_le_bytes());
            for v in &mesh.verts {
                write_values(&mut out, &v.p.array())?;
                write_values(&mut out, &v.n.array())?;
                write_values(&mut out, &v.uv)?;
                write_values(&mut out, &v.tint.array())?;
                write_values(&mut out, &[v.style])?;
            }
            for i in &mesh.indices {
                out.extend_from_slice(&i.to_le_bytes());
            }
        }
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if !bytes.starts_with(MAGIC) || bytes.len() > MAX_BYTES {
            return Err("Invalid or oversized Schwartz level".into());
        }
        let mut reader = Reader(&bytes[MAGIC.len()..]);
        let actors = reader.count(MAX_ACTORS)?;
        let strokes = reader.count(MAX_STROKES)?;
        #[cfg(not(feature = "terrain"))]
        if strokes != 0 {
            return Err("Level contains height edits. Enable terrain.".into());
        }
        let models = reader.count(MAX_MODELS)?;
        let settings = reader.floats::<WORLD_SIZE>()?;
        validate_settings(&settings)?;
        let camera = Camera::decode(&reader.floats::<CAMERA_SIZE>()?);
        let mut items = Vec::with_capacity(actors);
        for _ in 0..actors {
            items.push(Actor::decode(&reader.floats::<ACTOR_SIZE>()?).ok_or("Invalid actor data")?);
        }
        validate_actors(&items, models)?;
        #[cfg(all(feature = "renderer", not(feature = "scans")))]
        if items
            .iter()
            .any(|a| matches!(a.kind, kind::BOULDER | kind::SLAB | kind::CLIFF))
        {
            return Err("Rock mesh requires the scans module".into());
        }
        #[cfg(all(feature = "renderer", not(feature = "flora")))]
        if items
            .iter()
            .any(|a| matches!(a.kind, kind::FIR | kind::GRASS | kind::FLOWERS))
        {
            return Err("Plant mesh requires the flora module".into());
        }
        let mut brushes = Vec::with_capacity(strokes);
        for _ in 0..strokes {
            let values = reader.floats::<6>()?;
            if !matches!(values[4], 0. | 1. | 2. | 3.) {
                return Err("Unknown terrain brush".into());
            }
            brushes.push(Stroke::from(&values));
        }
        let mut meshes = Vec::with_capacity(models);
        for _ in 0..models {
            let n = reader.count(MAX_VERTICES)?;
            let m = reader.count(MAX_INDICES)?;
            if n * 48 + m * 4 > reader.0.len() || !m.is_multiple_of(3) || n < 3 || m < 3 {
                return Err("Invalid mesh header".into());
            }
            let mut mesh = Mesh::empty(n, m);
            for _ in 0..n {
                let v = reader.floats::<12>()?;
                mesh.verts.push(Vertex {
                    p: V3::from(&v),
                    n: V3::from(&v[3..]),
                    uv: [v[6], v[7]],
                    tint: V3::from(&v[8..]),
                    style: v[11],
                });
            }
            for _ in 0..m {
                mesh.indices.push(reader.count(n - 1)? as u32);
            }
            validate_mesh(&mesh)?;
            meshes.push(mesh);
        }
        if !reader.0.is_empty() {
            return Err("Unexpected data following level".into());
        }
        let ground = Ground::new(
            settings[field::TERRAIN] as u32,
            settings[field::SEED] as u32,
        );
        #[cfg(feature = "terrain")]
        let mut ground = ground;
        #[cfg(feature = "terrain")]
        for stroke in brushes {
            ground.brush(stroke);
        }
        let scene = Scene {
            preset: None,
            settings,
            camera,
            actors: items,
            ground,
        };
        Ok(Self { scene, meshes })
    }
}
/// Recognise the embedded GLB signature, otherwise read an OBJ text file.
#[cfg(feature = "models")]
pub fn read_model(bytes: &[u8]) -> Result<Mesh, String> {
    if bytes.starts_with(b"glTF") {
        crate::model::from_glb(bytes)
    } else {
        crate::model::from_obj(
            std::str::from_utf8(bytes).map_err(|_| "Expected GLB or UTF-8 OBJ data")?,
        )
    }
}
fn validate_actors(items: &[Actor], models: usize) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    for a in items {
        if !ids.insert(a.id) || Actor::decode(&a.encode()).is_none() {
            return Err("Invalid or duplicate actor ID".into());
        }
        if a.kind >= CUSTOM + models as u32 {
            return Err("Missing custom mesh".into());
        }
    }
    Ok(())
}
fn validate_settings(s: &Settings) -> Result<(), String> {
    #[cfg(not(feature = "terrain"))]
    if s[field::TERRAIN] < 2.
        || (s[field::TERRAIN] == 2. && s[field::SEED] == crate::terrain::RANGE_SEED as f32)
    {
        return Err("Level requires terrain support".into());
    }
    let seed = s[field::SEED];
    if !matches!(s[field::TERRAIN], 0. | 1. | 2. | 3.)
        || seed.fract() != 0.
        || !(0.0..=65535.).contains(&seed)
        || s.iter().any(|v| !v.is_finite() || v.abs() > 100_000.)
    {
        return Err("Invalid level settings".into());
    }
    Ok(())
}
fn validate_mesh(mesh: &Mesh) -> Result<(), String> {
    let n = mesh.verts.len();
    let m = mesh.indices.len();
    if !(3..=MAX_VERTICES).contains(&n)
        || !(3..=MAX_INDICES).contains(&m)
        || !m.is_multiple_of(3)
        || mesh.indices.iter().any(|&i| i as usize >= n)
        || mesh.verts.iter().any(|v| {
            !v.p.finite()
                || !v.n.finite()
                || !v.tint.finite()
                || !v.style.is_finite()
                || !v.uv.iter().all(|f| f.is_finite())
                || v.style < 0.
                || v.p.abs().max_component() > 1e6
        })
    {
        return Err("Invalid triangle mesh".into());
    }
    Ok(())
}
fn write_values(out: &mut Vec<u8>, values: &[f32]) -> Result<(), String> {
    for v in values {
        if !v.is_finite() {
            return Err("Non-finite level value".into());
        }
        out.extend_from_slice(&v.to_le_bytes());
    }
    Ok(())
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let (data, tail) = self.0.split_at_checked(4).ok_or("Truncated count")?;
        self.0 = tail;
        let n = u32::from_le_bytes(data.try_into().unwrap()) as usize;
        if n > max {
            return Err("Count or index out of bounds".into());
        }
        Ok(n)
    }
    fn floats<const N: usize>(&mut self) -> Result<[f32; N], String> {
        let (data, tail) = self.0.split_at_checked(4 * N).ok_or("Truncated record")?;
        self.0 = tail;
        let mut result = [0.; N];
        for (out, bytes) in result.iter_mut().zip(data.as_chunks::<4>().0) {
            *out = f32::from_le_bytes(*bytes);
            if !out.is_finite() {
                return Err("Non-finite record".into());
            }
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "terrain")]
    use crate::mesh::BASE;
    use crate::terrain::STAGE;
    #[cfg(feature = "terrain")]
    #[test]
    fn portable_level_round_trip() {
        let mut a = Level::new(STAGE, 42);
        let mut m = Mesh::default();
        m.cuboid(ZERO, ONE, BASE);
        let model = a.register(m).unwrap();
        let id = a.scene.spawn(Actor::new(model, Y)).unwrap();
        a.scene.ground.brush(Stroke {
            x: 1.,
            z: 2.,
            radius: 3.,
            amount: 1.75,
            ..Default::default()
        });
        let bytes = a.encode().unwrap();
        let b = Level::decode(&bytes).unwrap();
        assert_eq!(b.scene.actors[0].id, id);
        assert_eq!(b.scene.actors[0].kind, model);
        assert_eq!(b.meshes[0].indices.len(), 36);
        assert_eq!(a.scene.ground.height(1., 2.), b.scene.ground.height(1., 2.));
        assert_eq!(b.encode().unwrap(), bytes);
        for i in 0..bytes.len() {
            assert!(Level::decode(&bytes[..i]).is_err());
        }
        let mut corrupt = bytes.clone();
        let len = corrupt.len();
        corrupt[len - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Level::decode(&corrupt).is_err());
    }
    #[test]
    fn reject_bad_values() {
        let a = Level::new(STAGE, 44);
        let mut bytes = a.encode().unwrap();
        bytes[32..36].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Level::decode(&bytes).is_err());
        let mut a = Level::new(STAGE, 4);
        a.scene.spawn(Actor::new(CUSTOM, ZERO)).unwrap();
        assert!(a.encode().is_err());
        assert!(a.scene.spawn(a.scene.actors[0]).is_err());
    }
}
