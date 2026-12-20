# Reflections and screen-space indirect lighting

Choose `reflections` for nearby glossy reflections, `indirect` for ambient occlusion and diffuse colour transfer, or both. Each requires only the renderer and its prerequisites. Desktop OpenGL, WebGL 2 and [WebGPU](webgpu.md) support them. The independent [radiance](radiance.md) module supplies light from outside the camera view.

## Try a polished surface

The [material example](../examples/reflections.rs) places gold, silver and copper spheres on a polished deck above the lake. Generate the level and open it in the Linux player from the engine directory.

```sh
cargo run --release --features levels,terrain --example reflections -- reflections.scw
cargo build --release --features desktop,showcase --bin schwartz-player
./target/release/schwartz-player --level reflections.scw --quality 3
```

The camera starts in free flight. Move sideways with **A** and **D** to see a neighbouring sphere slide across the silver one. Press **G** to cycle quality. At Medium the deck reflects the sky. At High and Ultra the stands and their illuminated rings appear in the deck too.

To package the same level for the browser, install the `wasm32-unknown-unknown` Rust target and run the following command.

```sh
python3 build.py --level reflections.scw --title "Reflections" --out dist/reflections.html
```

## Adjust a material

The spheres use a metalness of 0.94. From left to right, their roughness values are 0.10, 0.18 and 0.45. Try changing the deck's roughness from 0.19 to 0.35, then regenerate the level. Reflections soften and the sky contributes more. For wet stone, keep metalness at zero and lower roughness. The reflection is strongest at a grazing angle.

## What the renderer can see

The [GLSL](../shaders/composite.frag) and [WGSL](../web/gpu/reflections.wgsl) shaders trace one reflected ray per eligible glossy pixel. Projecting the ray into screen coordinates and hardware depth allows a direct depth comparison at each step. After a crossing, the shader narrows the interval and checks the depth error in metres to reject false hits at silhouettes. It filters the original HDR lighting around a hit according to roughness, then replaces the corresponding share of the environment reflection. The `water` module, when available, handles the lake separately.

| Quality | Screen-space depth samples per ray | Maximum ray length |
|---|---|---|
| Low and Medium | Disabled | — |
| High | Up to 13 samples and 5 refinements | 33 m |
| Ultra | Up to 21 samples and 6 refinements | 54 m |

Only the frontmost visible surfaces are available. Thin geometry can be missed, and hidden or off-screen objects can disappear from a reflection. Hits fade toward the screen edge and at long distances. A miss leaves the environment lighting intact, including a world-space reflection if `radiance` is active. The pass reads the original lighting buffer, so it cannot trace a mirror inside a mirror. With temporal history the filter orientation follows an eight-frame sequence. The first frame after a cut uses a fixed orientation.

For narrow distant objects, [hierarchical reflection tracing](hierarchical_reflections.md) adds an optional WebGPU search on sharp surfaces. It uses the current opaque depth and keeps the same material response and off-camera reflection inputs.

## Local HDR reflection maps

The optional `reflection_maps` module adds a scene-specific environment to desktop OpenGL, WebGL 2 and WebGPU. A polished surface can show a row of buildings behind the camera. Where the screen trace finds a valid hit, current lighting replaces the matching part of the stored environment. The shader rejects samples across depth and normal breaks before widening the filter for rough materials.

Load a [baked atlas](../examples/showcase/bake/reflections/README.md) with the native player's `--reflection-maps night.scre` flag or the browser SDK.

```js
const response = await fetch("night.scre");
if (!response.ok) throw Error(response.statusText);
engine.setReflectionMaps(new Uint8Array(await response.arrayBuffer()));
console.log(engine.lightingStats().reflectionMaps);
// Call engine.setReflectionMaps(null) to release the atlas.
```

In [Lower Sector](https://happycatkitten.github.io/Schwartz/#upgrades/4), three original reflection volumes and four street-level or elevated captures cover the tour. Press **R** in the running scene to toggle the maps. The hosted player downloads one atlas for the selected time of day. Standalone files carry both. Each atlas packs six prefiltered levels for each of seven cubemaps in 12.31 MiB of RGBA8 texture storage. Sampling uses the two strongest local influences, a ray-box intersection, and the measured radial hit distance for polished materials. The second sample fades out at a change in probe selection.

Captured objects stay fixed until a new atlas is supplied. The proxy boxes approximate the surrounding geometry. Moving objects rely on screen-space hits or the separate [moving probe](local_lighting.md) system. The roughness filter cannot recover detail finer than a capture texel. Run `node tests/reflections_gpu.mjs` for the screen-space regression and [the showcase checks](../tests/showcase/README.md) with `--captures` for a controlled off-camera gradient.

The [WebGPU sampler](../web/gpu/captures.wgsl) reads the same SCRE atlas and radial depths. Environment lighting and the [screen-space pass](../web/gpu/reflections.wgsl) apply identical probe selection and roughness weights, so a valid hit replaces the corresponding environment contribution once. A rejected file leaves the previous maps intact. Clearing the maps returns the texture to a 1 × 1 placeholder. The [browser comparison](local_lighting.md#compare-the-browser-backends) checks these transitions and the effect of valid screen hits on a mirror.

## Diffuse return and occlusion

The half-resolution pass spans half the render width and height, so a 1280 × 720 frame uses a 640 × 360 buffer. [GLSL](../shaders/indirect.frag) and [WGSL](../web/gpu/indirect.wgsl) gather nearby depth and lighting on a rotating spiral. Low takes six samples per pixel, Medium ten and High or Ultra sixteen. The radius ranges from 0.55 to 3.8 metres. Geometry above the receiver's tangent plane can occlude light. A surface facing the receiver can also transfer colour.

The [compositor](../web/gpu/screen_light.wgsl) reconstructs each full-resolution pixel from four neighbouring samples, reducing their influence across depth discontinuities. It applies the occlusion and diffuse terms after reflections, before atmospheric attenuation. The WebGPU path bypasses its spatial edge filter for these effects. Add `taa` or `upscale` for temporal smoothing. Thin objects, image edges and disocclusions may still show noise or light loss.

Use the SDK to inspect the contributions. The gather pass is skipped when both strengths are zero. `BOUNCE` also controls the diffuse return from `radiance`.

```js
engine.settings[17] = 0.72; // AO
engine.settings[18] = 0.9;  // BOUNCE
engine.updateSettings();
engine.debug = 3;           // Occlusion
engine.draw(0);
engine.setRadiance?.(false);
engine.debug = 4;           // Screen-space bounce
engine.draw(0);
engine.debug = 0;           // Composited view
```

With `radiance` active the **Bounce** diagnostic displays the world-space volume. The example switches that volume off to show the screen-space contribution.

## Compare the browser backends

The [test](../tests/indirect_gpu.mjs) forces separate WebGPU and WebGL 2 contexts with half-float HDR targets. Generate Afterglow and the two circuit levels, then serve the repository from its root.

```sh
mkdir -p dist
cargo run --release --example radiance_gallery --features levels,radiance -- dist/afterglow.scw
cargo run --release --example slipstream --features levels -- dist/slipstream.scw
cargo run --release --example slipstream --features levels -- dist/nightshift.scw --night
for scene in afterglow slipstream nightshift; do
    python3 build.py --compact --modules webgpu,indirect,reflections \
        --level "dist/$scene.scw" --sdk-only --sdk "dist/$scene.mjs"
done
python3 -m http.server 8000 --bind 127.0.0.1
```

With [the project root](http://127.0.0.1:8000/) open in the browser, run this in the console.

```js
const {verifyIndirectGPU} = await import("./tests/indirect_gpu.mjs");
for (const scene of ["afterglow", "slipstream", "nightshift"]) {
    const report = await verifyIndirectGPU(await import("./dist/" + scene + ".mjs"));
    console.log(scene, report.results.combined);
}
```

The test reads the half-size buffer, the original lighting pass and the composited HDR frame before tone mapping. It verifies that occlusion darkens the scene, diffuse transfer adds light, High and Ultra produce reflections, and turning effects off removes their contribution. It also checks diagnostic views, fog, resize, and temporal sampling when enabled. The two circuit levels here use their starting cameras with the selected rendering modules only.

These measurements come from an AMD Radeon Rembrandt at 640 × 360, High quality, AO 0.72, bounce 0.9 and fog disabled. Each number is a mean absolute difference per linear RGB channel. The first two columns compare each backend against its own original lighting. The last two compare WebGPU with WebGL 2, first on the full frame and then on just the change from the original lighting.

| Scene | WebGPU change | WebGL 2 change | Full frame difference | Effect difference |
|---|---:|---:|---:|---:|
| Afterglow | 0.033282 | 0.033284 | 0.000012 | 0.000008 |
| Slipstream | 0.004994 | 0.005130 | 0.001488 | 0.000255 |
| Nightshift | 0.010027 | 0.010029 | 0.000043 | 0.000011 |

Small differences can arise from half-texel depth sampling, surface shading and the geometry visible in the original buffers. To exercise each module independently, repeat with `webgpu,indirect` and `webgpu,reflections`. The test selects the applicable cases from the SDK's module list.
