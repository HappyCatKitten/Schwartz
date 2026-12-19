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

`pose.sample(&clip, seconds)` seeks directly. `Playback::Once` holds the nearest endpoint outside the keyed interval. `Playback::Loop` wraps negative and positive times. Rust-authored tracks interpolate across any remaining gap between the last key and the first. GLB channels hold their endpoints until the clip clock wraps. If you include keys at both zero and the full duration, match their transforms for a seamless loop.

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

The [gull implementation](../src/animation/flock.rs) shares three poses among five birds. Each bird follows a banked flight path. A crossfade switches between a full wingbeat and a slower glide with delayed motion at the wrists and wingtips. The rig and clips are authored in Rust. To import a rig and clips from a binary glTF asset, enable both `animation` and `models` and use the [animated GLB loader](models.md#animated-glb).

## Reach and foot placement

Call [`TwoBone::solve`](../src/animation/ik.rs) after sampling the clip and before deforming the mesh. Supply three consecutive joint indices from a chain with uniform scales. Target and pole are points in model space. The pole steers the middle joint, such as a knee or elbow. At full weight the solver keeps both segment lengths, reaches as close as possible to the target, and returns `Reach { end, limited }`. Weight zero leaves the animated pose unchanged. Use `pose.orient_joint` for the final wrist or ankle orientation.

Enable `constraints` alongside `animation` for terrain and rigid-body contact. Create one persistent `FootPlant` per foot. This example uses a model whose ankle pivot is 85 mm above its sole and whose forward direction is negative Z.

```rust
use schwartz::{
    animation::{FootPlant, Pose, Transform, TwoBone},
    math::v,
    physics::Physics,
    terrain::Ground,
};

fn leg(hip: usize, knee: usize, ankle: usize) -> FootPlant {
    FootPlant::new(TwoBone::new(hip, knee, ankle), 0.085)
}

fn step(foot: &mut FootPlant, pose: &mut Pose, world: &Physics,
        ground: &Ground, model: Transform, stance: f32) -> Result<(), String> {
    let pole = v(0.1, 0.45, -1.2);
    let contact = foot.plant(pose, world, ground, model, pole, stance)?;
    if let Some(c) = contact {
        // c.hit is in world space. c.reach.end is in model space.
        let _needs_pelvis_adjustment = c.reach.limited;
    }
    Ok(())
}
```

Use a fresh animated pose each frame. Set `foot.ignore` to the controlled character’s body index. Adjust `rise` and `drop` in world metres. Each foot casts down and aligns the sole to a supporting surface with an upward normal component above 0.35. At stance weight 0.85 it locks to that support, following persistent moving platforms. The lock releases below 0.5. Pass zero during swing, and call `reset()` after teleporting. Streamed static colliders use a world-space lock and a fresh support query. The caller handles pelvis motion, stride planning and obstacles above the ankle.

## Hand an actor to physics

With `animation,constraints`, [`Ragdoll`](../src/animation/ragdoll.rs) creates a separate [physics world](constraints.md) from a sampled pose. This example makes two connected segments. A game typically defines one collider per major limb and several for the torso.

```rust
use schwartz::{
    animation::{Ragdoll, RagdollPart, Skeleton, Transform},
    math::{v, X, Y},
    physics::Shape,
    terrain::{Ground, STAGE},
};

fn fall() -> Result<(), String> {
    let rig = Skeleton::new([
        (None, Transform::at(Y * 1.4)),
        (Some(0), Transform::at(-Y * 0.4)),
    ])?;
    let mut pose = rig.pose();
    let shape = Shape::Box(v(0.065, 0.17, 0.065));
    let parts = [
        RagdollPart::new(0, -Y * 0.2, shape, 4.0),
        RagdollPart::new(1, -Y * 0.2, shape, 2.0).hinge(X, -2.2, 0.0),
    ];
    let mut body = Ragdoll::new(&pose, Transform::default(), &parts)?;
    body.set_velocity(v(1.0, 0.2, -0.5))?;
    let ground = Ground::new(STAGE, 0);
    for _ in 0..90 {
        body.step(&ground, 9.81);
    }
    body.write_pose(&mut pose, 1.0)?;
    Ok(())
}
```

- Select 1–128 distinct joints with one selected common root. Each connects to its closest selected ancestor. Intermediate helper nodes retain their local pose. Model and joint scales must be uniform and positive. Collider centers, box half extents and sphere radii use local metres before scaling. Mass is in kilograms.
- A ball joint accepts a maximum rotation from the handoff pose. A hinge takes a local unit direction and signed limits including zero. All angles use radians. `fixed()` welds the part to its parent. Iterative contact and angular limits allow some yielding under load.
- Advance one `physics::STEP` per `step` call at 90 Hz, using a fixed-step accumulator. Positive gravity points down. Add nearby colliders to `physics_mut()` and keep body indices stable. The actor interacts with those bodies and the supplied terrain. Separate ragdoll worlds do not exchange impulses with each other.
- `body(index)` resolves a skeleton joint to its physical body. `connection(index)` gives the parent constraint handle for setting break thresholds. A broken or removed connection lets the joint’s translation follow its detached body. A connected joint keeps its local offset.
- Sample the desired animation again before calling `write_pose` with a weight from zero to one. One gives full control to physics. For recovery, choose a nearby destination and lower the weight as the actor rises. Keep drawing with the original model transform until the switch back to regular animation. Collision hulls approximate clothing and skin.

## Shared pedestrian poses

The optional [`streets::people` example](../src/streets/people.rs) builds an original 17-joint rig, six outfits and two mesh resolutions. The model faces negative Z with the soles at local Y zero. Each `Pedestrian` provides a world matrix, style, gait and fixed phase offset measured in cycles. Use `speed(style, gait)` times the actor scale for travel in metres per second.

Pass visible pedestrians to `Crowd::sample(seconds, eye, people)` and draw each returned `(slot, mesh, transforms)` through `scene.skinned`. Reserve `SLOTS` consecutive mesh kinds. Within 26 m, each outfit has two idle, six walking and four jogging offsets. Beyond 26 m it has one idle, two walking and two jogging offsets. These 102 possible batches share one deformation per occupied slot. Distance changes can shift the phase slightly. These shared poses use procedural flat-ground foot placement. Give a nearby actor a separate pose to apply individual terrain IK.

For an individual fall, remove the person from regular batches, call `crowd.ragdoll(seconds, person, velocity)` and advance the returned `Fallen` at 90 Hz. Draw `sample()` in a dedicated mesh kind with the returned matrix. Pick a safe standing point near `center()`, preserve style and scale, and pass linear progress from zero to one to `recover(seconds, person, progress)`. The pose gathers onto one knee and rises before rejoining the gait. Use the same target in the crowd at the final frame. This transition assumes locally level support.

## Checks

```sh
cargo test --lib --features animation,models,constraints
cargo test --lib --features streets,models streets::people
cargo test --release --lib --features streets measure_crowd_cpu_cost -- --ignored --nocapture
```

The last command measures pose grouping, animation and CPU skinning after warmup. It excludes drawing, uploads, navigation and physics.
