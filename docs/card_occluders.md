# Moving shutters in the surface cache

A static [surface capture](card_cook.md) can stay resident while a door slides across an off-camera light. With `card_occluders`, the renderer intersects up to eight moving, opaque box actors with rays to the captured surfaces. Closing the shutter blocks the emitter in the polished receiver and darkens its diffuse spill. Opening it restores both contributions from the same material atlas.

## Authoring

Build with `--modules webgpu,levels,card_occluders,reflections` for both browser renderers. The `card_occluders` module enables `surface_cache`. Leave out `reflections` for diffuse lighting alone or `webgpu` for WebGL 2 alone. In Rust, select the Cargo feature with the same name.

Bake the room with the opening clear. Leave moving boxes out of the capture. A wall already baked into the static field will continue to occlude rays after the matching actor moves. The [Lightwell fixture](../examples/card_room.rs) can use `open.scw` and `open.bin` alone.

After loading that level and capture, the following code adds a shutter between the light panels and the camera. The position and size are in metres. The example uses the [actor helper](../web/actors.mjs).

```js
import {actors} from "./web/actors.mjs"

engine.setSurfaceCache(cards)
const scene = actors(engine)
const door = scene.add("box", {
    position: [9, 1.8, 2.46],
    size: [8.4, 3.8, 0.18],
    material: {color: [0, 0, 0], texture: -1}
})
engine.setSurfaceOccluders([door])

function setOpening(fraction) {
    scene.set(door, {position: [9 * fraction, 1.8, 2.46]})
}
```

Draw as usual after updating the pose. Use `engine.setSurfaceOccluders([])` or `engine.setSurfaceOccluders(null)` to clear the set. This leaves the actors themselves in the scene. The Rust equivalents are `Engine::set_surface_occluders(&[id])` and `Engine::set_surface_occluders(&[])`.

- The input is a list of distinct actor **IDs**. Indices can change when a list is reordered.
- Supply solid-colour boxes with material texture `-1`. Missing IDs, duplicates, glass, textured materials and unsupported shapes reject the whole edit. The previous registration survives a rejected call.
- A hidden, unloaded or subsequently ineligible actor temporarily leaves the ray tests. The renderer follows the registered ID again if it returns as an eligible visible box. It uses simulated poses when available.
- `NO_SHADOW` suppresses a box’s shadow on captured surfaces. The solid remains visible to diffuse and glossy rays. Set the actor’s hidden flag to remove it from both.
- Replacing or clearing the capture resets the selection. Re-register after installing another capture.

## How rays and updates work

Each box stores its world position, orientation, full material colour converted to linear light, diffuse weight, emission and shadow flag. The renderer transforms a world ray into box space and intersects three pairs of parallel planes. The closest box clips the remaining static trace. A nearer captured surface still wins. Black hits have full coverage, which prevents the environment reflection from showing through a closed shutter. Nearby screen-space hits continue to use the normal renderer.

Changed casters invalidate the direct-light atlas only in affected lamp regions and along the sun’s shadow direction. Both old and new extents count. Motion also invalidates diffuse probe history. Light and material changes use the same emission multiplier, metal partition and diffuse illumination as solid-colour cards. This model omits transparent transmission, texture lookups on moving objects and recursive specular reflections.

The feature uses one 544-byte uniform buffer, uploaded only when the visible table changes or on first use of a capture. It occupies uniform binding 1 on OpenGL and WebGL, and group 0 binding 101 on WebGPU. It adds no texture samplers or render passes. Omitting `card_occluders` removes the box table, registration API and analytic intersection shader.

## Verification

Run the [browser test](../tests/card_occluders.mjs) from the repository root with Rust, the Wasm target, Python and Playwright installed. Both runs exercise WebGPU and WebGL 2. The test can reuse a directory containing `open.scw` and `open.bin` and an SDK built with the modules above.

```sh
cargo test --locked --offline --no-default-features --lib --features card_occluders,reflections render::cache::
node tests/card_occluders.mjs
node tests/card_occluders.mjs --hardware
node tests/card_occluders.mjs --hardware path/to/room path/to/sdk.mjs
```

The test reads scene-linear HDR before tone mapping. It checks the partial slide, full blackout, restoration with the original sampling sequence, a rotated shutter, a luminous replacement material, shadow casting on the hidden disk, quality zero, capture replacement and unchanged texture identities. Only the test reads pixels back to the CPU.
