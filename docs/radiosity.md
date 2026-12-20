# Diffuse transfers on captured surfaces

A light behind an object can illuminate its front by first hitting a nearby wall. The optional `radiosity` module solves that part of the lighting across the [surface cache](surface_cache.md). The same Rust scheduler drives WebGPU, WebGL 2 and desktop OpenGL.

## Enable it

```sh
python3 build.py --compact --modules webgpu,radiosity,card_occluders,card_guides,reflections \
    --sdk-only --sdk dist/room.mjs
```

```js
import {createEngine} from "./room.mjs"
const engine = await createEngine(canvas, 0)
engine.setSurfaceCache(cards) // Uint8Array containing an SCCARDS1 capture
engine.quality = 2
engine.setRadiosity(2)        // extra bounces before the camera gather
engine.draw(0)
console.log(engine.lightingStats().radiosity)
```

Call `draw` each frame as usual. On a paused camera, keep drawing until `visible === bounces` and allow the ordinary probe history to settle. `setRadiosity(0)` releases the atlases. Omitting the module removes the pass, shader code and API. In Rust, use `engine.set_radiosity(2, None)?` and `engine.radiosity_stats()`.

For a fixed environment with a moving lamp, [transport links](transport_links.md) can reuse recorded visibility on WebGPU. The feature has its own memory ceiling and per-frame work limit.

## How light travels

1. The existing surface-light pass fills four texels per card with direct light, sky and emission.
2. The [solver](../src/render/cache/radiosity.rs) integrates incoming light on a hemisphere at each card’s coverage-weighted mean position and normal. Each hit supplies direct radiance plus the **previous complete** estimate of reflected radiance. The calculation multiplies this integral by diffuse reflectance, limited to 0.98 per channel. A ray hitting a card from behind stops without gathering the front’s energy.
3. The [GLSL](../shaders/radiosity.frag) and [WGSL](../web/gpu/radiosity.wgsl) passes use a stable, card-dependent rotation of cosine-weighted directions. With [emitter guides](card_guides.md), up to a third of the rays can aim at captured luminous panels. Both proposals contribute to the probability density. Only actual intersections supply light.
4. An iteration replaces the previous estimate. For example, the second iteration includes both paths of length one and paths of length two. Adding successive iterations together would count the first bounce multiple times.
5. The screen probes and glossy world rays sample the result. For visible hits the screen provides full-resolution lighting and the shader adds the indirect term only where the card's position and normal agree. Paths beyond the frame use world cards. The card inspection view still shows the direct atlas.

## Frame budget

`setRadiosity(bounces, rayBudget)` accepts zero through four transfers and 16,384 through 4,194,304 rays per frame. The default is off with a budget of 196,608 when enabled. The solver rounds down to complete 512-card rows. Entirely empty or black patches may cost fewer rays. The cost per ray varies with the scene and device. Level 0 bypasses this effect.

| Quality | Rays per card | Rows per default slice | Passes for one transfer on 127,294 cards |
| --- | ---: | ---: | ---: |
| Medium | 6 | 64 | 4 |
| High | 12 | 32 | 8 |
| Ultra | 20 | 19 | 14 |

Each complete iteration becomes available to the following frame. The two RGBA8 targets use a shared exponent per texel and together cost `4096 × ceil(cards / 512)` bytes. The Lightwell room uses 1,019,904 bytes. Neither target requires CPU readback.

- `visible` counts completed transfers available to readers, `written` counts the rows drawn this frame, and `passes` counts slices submitted since the current configuration was installed.
- `rows`, `bytes`, `budget`, `raysPerCard` and `bounces` describe allocation and work limits. `active` indicates the solver is in use, including a stationary, fully solved field.
- Camera movement, resize and budget changes preserve world lighting. A lamp, emitter, sun, sky, registered box or quality change invalidates the indirect solution. While lights or occluders keep moving, direct lighting stays current and the ordinary solver waits for a quiet frame. Changing the requested number of transfers restarts it. No partial atlas is sampled.

## Checks and limitations

```sh
cargo test --lib --features radiosity,card_occluders,card_guides,reflections render::cache::
node tests/radiosity.mjs
node tests/radiosity.mjs --hardware
cargo run --release --features desktop,levels,radiosity,reflections --bin schwartz-player -- \
    --headless --level dist/card-room/open.scw --surface-cache dist/card-room/open.bin \
    --radiosity 4 --quality 2 --frames 59 --size 640x360 --capture room.ppm
```

The [numerical test](../tests/radiosity.mjs) builds two parallel four-metre panels separated by half a metre. The far panel emits red. A camera-independent read of the indirect atlas measures the additional outgoing red light. The following averages were identical on WebGPU and WebGL 2 in Brave on AMD RDNA 2 with the standard cosine sampler.

| Transfers | Near panel | Far panel |
| --- | ---: | ---: |
| 1 | 0.81090 | 0 |
| 2 | 0.81090 | 0.33423 |
| 3 | 0.95151 | 0.33423 |
| 4 | 0.95151 | 0.39353 |

The two panels gain light on alternating transfers. The test checks the upper bound from reflectance, zero green and blue, blackout, a moving shutter through an unfinished iteration, recovery, camera cuts, disabling and remounting. Closing the shutter reduces the transferred energy to zero. This demonstrates repeated transport on this fixture. It does not measure accuracy against a path-traced reference.

This is a low-frequency, static diffuse approximation. It samples one position per projected patch, traces up to 26 metres using a finite step count and omits multiple glossy scattering. Thin sheets, tiny light sources and multiple surfaces within a cell can lose detail or produce noise. Moving boxes affect visibility and direct light but have no stored indirect patch of their own. Avoid adding another bake of the same illumination without adjusting the mix.
