# World-space lighting

Enable `radiance` for diffuse colour bleed, emissive lighting and coarse glossy reflections from nearby geometry, including objects behind the camera. It requires only `renderer` and its prerequisites. Remove it from the build to omit the transport code, shaders and atlas. Both browser backends and the Linux renderer use the same Rust solver and atlas layout. [WebGPU](webgpu.md) samples the atlas with [WGSL](../web/gpu/radiance.wgsl). WebGL 2 and desktop OpenGL use [GLSL](../shaders/radiance.glsl).

The separate `indirect` module adds short-range screen-space occlusion and light. The `reflections` module adds sharper screen-space hits on top of the local reflection fallback. All three can be selected independently.

For long traversals, add `radiance_stream` and call `engine.configureRadianceStream()` to keep two lighting grids centred on the camera. [Lightwalk](../benchmarks/Lighting/volume.md) documents the per-frame surface budget, telemetry, paired WebGPU and WebGL 2 results, and remaining limitations.

## Lower Sector

Open [Lower Sector](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact) and press **R** on the first shot. In **Effects**, turn on **Indirect view**. Change **Test light** from amber to cyan, then toggle **Dynamic bounce**. Watch the light reflected onto nearby walls and the truck. Closing the panel resumes the tour if it was playing.

The scene anchors a 60 × 30 × 60 m field around the street. The camera can move without shifting the voxel grid. Geometry and probe visibility are reused when only the lights change. The daylight shader keeps the baked sky visibility and blends out the stored sun bounce where the live field is reliable. At night the field supplements local lightmaps. This is a hybrid approximation and can double-count some static light.

With `surfaces` enabled, [the cooker](../tools/bounce_cook.py) builds a small table of linear albedo, metalness, emission and alpha coverage. It downsamples each surface to 32 × 32, keeping thin emissive details and reducing diffuse reflectance for metals. The solver samples the table with the mesh UVs. Supply the returned bytes after loading the scene.

```js
engine.configureRadiance({center: [-4, 6.75, 7], spacing: 1.25, maps: bounceBytes});
engine.setRadiance(true);
console.table(engine.lightingStats().radiance);
```

Spacing is in metres per voxel, between 0.125 and 4. A null center follows the camera. Call `engine.configureRadiance()` to restore the moving 0.5 m grid and clear the table. The Rust equivalent is `Field::configure`.

## Try the light gallery

In [Afterglow](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Afterglow.html), try **Isolate** to switch off everything except the hidden panel, then select **Ice** or **Amber**. Switch between **World GI** and **Screen only** to see how much of the light needs the field. The **Bounce** view displays the field contribution. The last camera turns around to reveal the emitter. To rebuild the lab interface, run `python3 examples/lab/pack.py radiance dist/gallery.mjs dist/Afterglow.html` after creating the SDK below.

Run these commands from the Schwartz directory. The [example](../examples/radiance_gallery.rs) builds a small room with a matte sphere, chrome, brass, skylight slats and a luminous panel directly behind the camera.

```sh
mkdir -p dist
cargo run --release --example radiance_gallery --features levels,radiance -- dist/gallery.scw
python3 build.py --compact --modules radiance,reflections,indirect,shadows,taa,bloom \
    --level dist/gallery.scw --sdk dist/gallery.mjs --out dist/gallery.html --native dist/gallery
./dist/gallery --headless --quality 2 --size 1280x720 --frames 17 --capture lit.ppm
./dist/gallery --headless --quality 2 --size 1280x720 --frames 17 --no-radiance --capture baseline.ppm
```

For browser-only builds, omit `--native dist/gallery`. Open `dist/gallery.html` to orbit the room. In `lit.ppm`, look for a warm rectangle in the chrome and red light on the left sphere. With `--no-radiance`, the panel vanishes from the reflection and the matte surface returns to neutral. The panel's local light radius is just five centimetres, so the direct lighting pass cannot reach the spheres.

To move the panel from the left to the right, serve the project root and put the following module script in a page beside `dist/gallery.mjs` with a canvas. See the [web SDK](web.md) and [actor helper](actors.md) for setup.

```js
import {createEngine} from "./gallery.mjs";
import {actors} from "../web/actors.mjs";

const engine = await createEngine(document.querySelector("canvas"));
const scene = actors(engine);
engine.quality = 2;
engine.resize();

function show(enabled, x, color, glow) {
    scene.set(47001, {position:[x, 2.38, 5.14], material:{color, glow}});
    engine.setRadiance(enabled);
    for (let frame = 0; frame < 16; ++frame) engine.draw(1 / 60);
    console.table(engine.lightingStats().radiance);
}

show(true, -1.85, [1, 0.39, 0.11], 2.45);
document.querySelector("canvas").onclick = () => {
    show(true, 1.75, [0.04, 0.72, 1], 4.25);
};
```

Set both calls to `false` for a control. The panel stays off screen and neither the colour nor the position should affect the image. Drawing 16 frames gives the field and the temporal filter time to settle for a still. For animation, update the panel once per displayed frame and call `draw` once.

## What the renderer computes

1. The [surface grid](../src/radiance/grid.rs) covers 48 × 24 × 48 cells. At the default 0.5 m pitch, it spans 24 × 12 × 24 metres. It samples the terrain, rasterizes static geometry and adds moving actors from the current poses. Mesh instances share a quantized triangle representation. An invisible actor contributes no surface. `NO_SHADOW` disables direct shadow casting while keeping the surface visible to bounce and reflection rays.
2. The [transport solver](../src/radiance/trace.rs) walks the grid to test sun and local light visibility. It computes the radiance leaving both sides of each surface independently. Linear diffuse reflectance, metalness and emission determine how much light returns.
3. Each unoccupied probe integrates 32 deterministic rays into six cosine-weighted directions. A second diffuse pass samples those results in front of nearby surfaces, checks visibility and returns a fraction of the reflected energy. Both passes reuse cached ray intersections. A point light changing colour or intensity requires no new probe rays when geometry is unchanged.
4. The lighting shader blends up to eight nearby probes and combines the three signed directions facing the receiver. It rejects occupied probes, favours probes on the front side and fades contributions through nearby walls. Sky visibility controls ambient fill. `BOUNCE` scales the diffuse return and `AMBIENT` controls sky strength. Setting `AMBIENT` to zero preserves local light and emissive contributions. Near the grid boundary lighting fades back to the environment.
5. On glossy surfaces the shader walks a reflected ray through the same world cells. It filters hits on higher settings and blends distant or rough reflections back to the environment. Screen-space reflections, if enabled, can supply finer visible detail.

## Frame cost and memory

A new volume resolves immediately. A small camera translation snaps the grid in steps of four cells, keeps overlapping probes at their original world positions and resolves newly exposed strips. When occupancy in the overlap is unchanged, the solver remaps surface hits and continues previously open rays from the former volume edge. A teleport or a change of cell size resolves the entire volume. After motion stops, the following limits apply.

| Quality | Frames to settle after an edit | Maximum reflection steps | Hit filtering |
| --- | ---: | ---: | --- |
| 0 | 8 | 0 | Environment |
| 1 | 6 | 14 | Single cell |
| 2 | 4 | 25 | Bilinear and roughness filter |
| 3 | 3 | 25 | Bilinear and roughness filter |

A cold solve can trace up to 221,184 probe rays, plus direct visibility checks. Stationary geometry and lighting reuse the field with no upload. GPU sampling still costs time even when the CPU cache is idle.

For edits affecting at most 128 occupied or vacated cells, the solver walks the 32 ray paths backwards from each changed cell. Each probe tracks a bit per ray until its next update. This covers both newly blocked paths and the background revealed when a blocker moves. A probe that emerges from inside geometry traces all its rays immediately. Cached hits refer to cell locations, so reordering or recolouring a surface leaves visibility intact. Larger edits use the ordinary interleaved solve. Pulsing a fixed source can leave every ray valid, although the lighting still needs to update.

The 288 × 336 RGBA8 atlas is 387,072 bytes per full upload. The first 192 rows hold the inward-facing radiance of surface voxels. Six bands of 24 rows hold the directional values of the 24 × 12 × 24 probes. RGB uses square-root encoding over linear values from zero to eight. Each probe's alpha encodes sky visibility and two adjacent-wall flags. CPU grids, ray links, mesh proxies and the upload buffer consume additional memory. A new empty scene requires only a one-pixel placeholder.

Use `engine.lightingStats().radiance` in the SDK or `engine.renderer.radiance.stats` in Rust. `active` counts usable probes, `occupied` counts surface cells, `updates` counts field refreshes and `bytes` gives the active atlas size. The Rust [field](../src/radiance.rs) also reports `rays`, `updated`, `pending` and `rasterizations`. A settled frame has `pending == 0`. After toggling the feature off, the renderer can retain its previous allocation for reuse.

For custom Rust hosts, create one `Field::new(&scene)`, register mesh kinds with `custom` and scatter with `set_environment`. Call `ground(&scene.ground, eye)` before `update` and consume `upload()` when it returns data. Call `set_scene` after replacing terrain, then reapply scatter and replace any custom meshes. `sample(point, normal)` returns diffuse incident light divided by π, sky visibility and confidence before shader grading. The built-in renderer already drives this sequence.

## Limits and checks

This is a finite probe volume. Thin walls and narrow openings can disappear or thicken, small sources can miss probes, fast motion can leave several frames of lag and glossy silhouettes can look blocky. Reflection cells store only the side facing the volume centre. Roughness at or above 0.58 or cells at least 1 m across use the environment fallback for glossy reflections. Materials without an imported table use a single colour per mesh. Grass cards, individual leaves and skin deformations are omitted. Large static meshes are simplified for the cache, with at most 16,384 triangles per proxy and a bounds fallback past the raster budget. For streamed meshes, `Engine::mount_geometry` registers the root mesh as the lighting proxy. Finer streamed pages do not trigger a new lighting solve. No scene-wide bake or hardware ray tracing is required.

```sh
cargo test --release --features levels,radiance --test radiance --example radiance_gallery
cargo test --release --features radiance --lib radiance::
```

The [tests](../tests/radiance.rs) isolate sun and point-light occlusion, a second diffuse return, actual openings in custom meshes, source motion, interrupted updates, pulse timing, sky visibility, cache reuse and agreement between scrolled and freshly solved volumes.

## Check a room with zero ambient light

Build `dist/gallery.mjs` as above and run `python3 -m http.server 8000 --bind 127.0.0.1` in the project root. With that root open at `http://127.0.0.1:8000/`, run this in the browser console.

```js
const {verifyGallery} = await import("./tests/radiance_web.mjs");
await verifyGallery(await import("./dist/gallery.mjs"));
```

The [browser test](../tests/radiance_web.mjs) turns off the sun, ambient light, bloom and all emitters except the hidden panel. It reads two regions at 640 × 360, checks both surfaces respond to the warm and cool panel, verifies the field settles and compares the two disabled images byte for byte. It returns average 8-bit RGB values. An AMD Rembrandt WebGL 2 run produced these results with the full gallery build and the minimal `radiance` build.

| Surface | Warm panel | Panel off | Cool panel |
| --- | --- | --- | --- |
| Matte | 127, 32, 8 | 0, 0, 0 | 2, 36, 56 |
| Chrome | 79, 30, 7 | 0, 0, 0 | 3, 69, 92 |

In a matching native OpenGL capture with the same room and the same three panel states, the matte readings were identical and the chrome values differed by at most three units per channel. The browser test checks the light response without requiring exact RGB values across drivers.

## Compare WebGPU with WebGL 2

With `dist/gallery.scw` from the first example, build a second SDK and serve the project root. Use a browser with WebGPU and WebGL 2 floating-point render targets. Include only [modules supported by WebGPU](webgpu.md) for this comparison. Selecting an unsupported effect causes the packager to omit the WebGPU code.

```sh
python3 build.py --compact --modules webgpu,radiance --level dist/gallery.scw \
    --sdk-only --sdk dist/gallery-gpu.mjs
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [the server root](http://127.0.0.1:8000/) and run this in the console.

```js
const {verifyRadianceGPU} = await import("./tests/radiance_gpu.mjs");
const report = await verifyRadianceGPU(await import("./dist/gallery-gpu.mjs"));
console.table(report.errors);
```

The [test](../tests/radiance_gpu.mjs) forces separate WebGPU and WebGL 2 canvases. It measures scene-linear RGB in 640 × 360 half-float targets before exposure and tone mapping. An opaque shutter behind the camera blocks the panel without changing the visible geometry. Other checks cover all four quality settings, diffuse and glossy energy in isolation, the roughness cutoff, the **Bounce** diagnostic (`engine.debug = 4`), a moving source and sky occlusion. Pixel readback is confined to the test.

On an AMD Radeon Rembrandt, the two APIs gave these region averages to four decimal places. A value of zero in the shutter column means that both the diffuse return and the reflected panel disappeared.

| Region | Warm panel, red | Shutter closed, red | Reopened, red | Diffuse only, red | Glossy only, red | Cool panel, blue |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Matte | 0.2124 | 0 | 0.2124 | 0.2124 | 0 | 0.0621 |
| Chrome | 0.2762 | 0 | 0.2762 | 0.0076 | 0.2686 | 0.5462 |
| Brass | 0.1049 | 0 | 0.1049 | 0.0189 | 0.0860 | 0.0444 |

Across all 16 cases the largest whole-frame mean absolute RGB difference was 0.0000021 or less. Repeating the test with `shadows,bloom,skies,spotlights,terrain,textures,occlusion,virtual_geometry,profiling` added to the modules gave a worst mean below 0.000080. Individual pixels can differ more. At most 44 of 230,400 pixels in a frame differed by over 0.02 in any channel in these runs.

## Measure frame cost

For timing, use the same camera path with and without the module active. Run both commands several times on an idle GPU. Compare synchronized frame-time percentiles since recentering can be more expensive than the median frame.

```sh
cargo run --release --features desktop,showcase,radiance --bin schwartz-player -- \
    --headless --scene relay --size 1280x720 --quality 2 --benchmark --frames 360
cargo run --release --features desktop,showcase,radiance --bin schwartz-player -- \
    --headless --scene relay --size 1280x720 --quality 2 --benchmark --frames 360 --no-radiance
```
