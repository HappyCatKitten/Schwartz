# Skeletal animation

Enable `animation` to build skeletons, sample and blend clips, and deform indexed meshes on the CPU. This feature pulls in `geometry` and works without a window or graphics context. The optional `wildlife` feature includes the gulls in Sunken Relay.

Run the [pennant example](../examples/animate.rs) from the Schwartz directory. It prints the tip of a three-joint ribbon as a gust builds and subsides.

```sh
cargo run --no-default-features --features animation --example animate
```

## Build the rig once

1. Call `Skeleton::new` with pairs of parent indices and local bind transforms. Roots use `None`. List each parent before its children. The index of a joint is its position in that list.
2. Call `rig.bind(mesh, weights)` with indexed triangles in model space. Supply one `Weights` per vertex and nonzero normals. Use `Weights::rigid(j)` for a single joint, `Weights::pair(a, b, t)` to shift influence from A to B as `t` increases from 0 to 1, or specify four joint indices and weights. The rig normalizes finite, nonnegative weights with a positive sum and computes inverse bind matrices.
3. Build clips with `rig.clip(duration, playback, tracks)`. A track pairs a joint index with strictly increasing `(time, transform)` keys. Times are seconds within the clip. Each key supplies the complete local transform relative to the parent. Start from the bind transform when changing a single channel. Untracked joints use their bind transforms.
4. Allocate a pose with `rig.pose()`. Share the same rig and clips across actors. Clone the skin for each independently deformed mesh. Clones share immutable bind vertices and keep separate output buffers.

Each transform scales, rotates and then translates. All three scale components must be positive. Joint indices fit in a `u16`. Build related poses, clips and skins from the same skeleton or one of its clones.

## Sample a frame

`pose.sample(&clip, seconds)` seeks directly. `Playback::Once` holds the nearest endpoint outside the keyed interval. `Playback::Loop` wraps negative and positive times and interpolates across the remaining gap from the last key to the first. If you include keys at both zero and the full duration, match their transforms for a seamless loop.

For a transition, call `pose.blend((&idle, idle_time), (&walk, walk_time), weight)`. The clocks are independent. Zero selects the first clip and one selects the second. Translation and scale blend linearly. Rotation takes the shorter arc between normalized quaternions. Use intermediate keys to author turns greater than 180 degrees.

After sampling, use `pose.set_local` for procedural adjustments. `pose.matrices()?` gives the current joint transforms in model space for attachments. `skin.deform(&mut pose)?` returns the updated mesh. Each frame starts from the original vertices. Linear blend skinning updates positions and transforms normals with each joint’s inverse transpose before blending and normalizing them. It leaves indices, UVs and vertex materials untouched.

## Draw an animated mesh

With `renderer` and `animation` enabled, reserve a free custom mesh kind for each distinct pose. This helper samples a clip and draws all copies that share the pose.

```rust
use schwartz::{
    animation::{Clip, Pose, Skin},
    engine::Engine,
    math::M4,
    scene::{kind, Surface},
};

fn draw(
    engine: &mut Engine,
    pose: &mut Pose,
    clip: &Clip,
    skin: &mut Skin,
    instances: &[M4],
) -> Result<(), String> {
    pose.sample(clip, engine.time)?;
    let mesh = skin.deform(pose)?;
    engine.draw_with(|scene| {
        scene.skinned(kind::CUSTOM, mesh, instances, Surface::default(), 42);
    });
    Ok(())
}
```

This example assumes the first custom mesh kind is unused and assigns the batch object ID 42. Choose a free kind from `kind::CUSTOM` through `kind::CUSTOM + 255`. Keep the vertex count, index list and topology fixed for that kind. Submit all animated batches in one `draw_with` callback. The renderer reuses geometry for additional views such as reflections and shadows.

The [gull implementation](../src/animation/flock.rs) shares three poses among five birds. Each bird follows a banked flight path. A crossfade switches between a full wingbeat and a slower glide with delayed motion at the wrists and wingtips. The rig and clips are authored in Rust. Model import and level files currently carry static mesh geometry only.
