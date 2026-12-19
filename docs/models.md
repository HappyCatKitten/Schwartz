# Model import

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

## Static format coverage

- **GLB** uses the default scene or the first scene. It flattens nested matrices and translation, rotation and scale, corrects reflected winding, and transforms normals by the inverse transpose. Triangle lists, strips and fans accept unsigned 8-, 16- or 32-bit indices or sequential vertices. Interleaved attributes and byte offsets are supported. The importer keeps `TEXCOORD_0` and multiplies `COLOR_0` by the material’s base color factor. Missing normals produce flat faces.
- **OBJ** supports positions, optional RGB vertex colors in [0, 1], texture coordinates, normals and positive or relative face indices. It triangulates simple planar polygons, including concave outlines. Export explicit normals for smoothing groups.
- **Limits** are 64 MiB per file, 8 MiB of GLB metadata, 1,000,000 vertices and 6,000,000 indices after expansion. Keep each position component within ±1,000,000 units. OBJ faces allow up to 512 corners. Triangulate large polygons before export.
- **Omissions** include image textures, transparency, OBJ material libraries, animation and morph targets. UVs remain available in the mesh. Bake skinned poses and expand GPU instances before export. Sparse accessors, required extensions, Draco and meshopt compression are unsupported. The importer never opens external resources.

## Animated GLB

Enable `models,animation` to call [`model::from_animated_glb`](../src/model/glb/animated.rs) in native Rust or Rust compiled to WebAssembly. Load the bytes once. Keep the rig, clips and bind vertices and give each independently animated character its own pose and skin output buffer.

```rust
use schwartz::{
    animation::{Playback, Pose},
    mesh::Mesh,
    model::{self, AnimatedModel},
};

fn load(bytes: &[u8]) -> Result<(AnimatedModel, Pose), String> {
    let mut actor = model::from_animated_glb(bytes)?;
    let pose = actor.rig.pose();
    if let Some(clip) = actor.clips.first_mut() {
        clip.set_playback(Playback::Loop);
    }
    Ok((actor, pose))
}

fn frame<'a>(actor: &'a mut AnimatedModel, pose: &mut Pose, secs: f32)
    -> Result<&'a Mesh, String>
{
    if let Some(clip) = actor.clips.first() {
        pose.sample(clip, secs)?;
    }
    actor.skin.deform(pose)
}
```

The [animation guide](animation.md#draw-an-animated-mesh) shows how to draw the result. The preview commands, browser `importModel`, `model::from_glb` and saved level meshes use static geometry. Keep the source GLB alongside a level when the game needs to reconstruct an animated actor.

### What the loader preserves

- **Hierarchy.** The selected scene becomes one parent-first skeleton, including helper nodes and rigid props. `joint_for_node(source_index)` resolves the original node number. `find_joint(name)` and `find_clip(name)` return the first match. Inspect `source_nodes`, `joint_names`, and `clip_names` when names repeat. A node shared by skins that need different inverse bind matrices can gain an unnamed helper joint.
- **Skinning.** Each mesh primitive maps its local `JOINTS_0` palette to skeleton indices. Supply up to four influences with `WEIGHTS_0`. Missing inverse bind matrices default to identity. Rigid attachments follow their mesh node. Skinned positions use joint transforms and inverse binds, so a separate mesh-node transform is never applied twice. These conventions follow the [Khronos glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#skins).
- **Animation.** Translation, rotation and scale channels keep their own key times and interpolation modes. `STEP` holds the prior value. `LINEAR` uses shortest-arc spherical interpolation for rotation. `CUBICSPLINE` scales tangents by segment duration and normalizes sampled quaternions. Each imported clip starts in `Playback::Once` and lasts until the final key of its active scene channels. Channels on unselected nodes are skipped. The [glTF animation section](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#animations) describes the source format.

### Export constraints

Use a self-contained GLB with the same geometry and file-size limits as static import. Supply float translations and scales. Use positive scales, unmirrored transforms and affine matrices without shear on rig nodes. Export animated nodes as separate translation, rotation and scale properties. Cubic scale curves need positive Bézier control points. Expand GPU instances, remove morph targets and reduce skin weights to four influences before export. All joints of a skin must lie in one rooted tree in the selected scene.

The loader accepts up to 4,096 nodes including additional bind helpers, 65,536 palette entries across referenced skins, 1,024 clips and 262,144 joint slots across clips. The animation value budget is one million vectors including cubic tangents. Use strictly increasing float key times from zero to one million seconds. Names are limited to 4,096 UTF-8 bytes.
