# Static models

Export a binary glTF 2.0 file (`.glb`) with embedded, uncompressed geometry or a UTF-8 Wavefront `.obj`. Use a right-handed coordinate system with +Y up. Include normals to keep smooth shading and avoid duplicating vertices at each face.

## Preview a model

From the engine directory, replace `prop.glb` with the path to your asset. Either command works with OBJ too.

```sh
cargo run --release --features desktop,models --bin schwartz-player -- --model prop.glb
python3 build.py --model prop.glb --out dist/prop.html
```

The preview centers and scales the model for free flight. Direct imports preserve the source origin and units.

## Place a model in a level

```rust
use schwartz::{level::Level, math::{v, ONE}, model, scene::Actor};

fn place(level: &mut Level, bytes: &[u8]) -> Result<u32, String> {
    let kind = level.register(model::from_glb(bytes)?)?;
    let mut prop = Actor::new(kind, v(0., 1., 0.));
    prop.mat.color = ONE;
    prop.mat.texture = -1;
    level.scene.spawn(prop)
}
```

For OBJ use `model::from_obj(text)?` with a `&str`. Pass the same `kind` to more actors to share the geometry. The example returns the spawned actor’s ID. Each import produces one opaque indexed mesh with style 0. Actor color multiplies its vertex tints.

In the browser SDK, pass a `Uint8Array`, `ArrayBuffer` or OBJ string to an initialized engine. Use a free slot from 0 to 255. Reusing a slot replaces that mesh for all its actors.

```js
const kind = engine.importModel(bytes, 0)
engine.addActor(engine.createActor(kind, [0, 1, 0]))
engine.updateActors()
```

## Format coverage

- **GLB** uses the default scene or the first scene. It flattens nested matrices and translation, rotation and scale, corrects reflected winding, and transforms normals by the inverse transpose. Triangle lists, strips and fans accept unsigned 8-, 16- or 32-bit indices or sequential vertices. Interleaved attributes and byte offsets are supported. The importer keeps `TEXCOORD_0` and multiplies `COLOR_0` by the material’s base color factor. Missing normals produce flat faces.
- **OBJ** supports positions, optional RGB vertex colors in [0, 1], texture coordinates, normals and positive or relative face indices. It triangulates simple planar polygons, including concave outlines. Export explicit normals for smoothing groups.
- **Limits** are 64 MiB per file, 8 MiB of GLB metadata, 1,000,000 vertices and 6,000,000 indices after expansion. Keep each position component within ±1,000,000 units. OBJ faces allow up to 512 corners. Triangulate large polygons before export.
- **Omissions** include image textures, transparency, OBJ material libraries, animation and morph targets. UVs remain available in the mesh. Bake skinned poses and expand GPU instances before export. Sparse accessors, required extensions, Draco and meshopt compression are unsupported. The importer never opens external resources.
