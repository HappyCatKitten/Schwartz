# WebGPU renderer

An opt-in `webgpu` feature packages a second device backend alongside WebGL 2. A game built without it keeps the original startup code, GLSL and WebGL host. Both paths use the same Rust scene, animation, physics, culling and draw lists. No other JavaScript engine or shader translator is involved.

## Play a game

```sh
python3 build.py --compact --game games/highline/game.toml \
    --modules webgpu,gameplay,checkpoint,occlusion,shadows,spotlights,bloom,jobs,profiling \
    --out dist/highline.html --sdk dist/highline.mjs --report dist/highline.json
python3 tools/serve.py dist --port 8000
```

Open [Highline](http://127.0.0.1:8000/highline.html). The standalone HTML also works offline. The frame-rate button opens the performance panel. **Renderer** reports the active API. **Save profile** downloads the most recent 240 frames or the shorter recording so far. Closing the panel stops its recording unless a benchmark is still running. See [profiling](budgets.md) for timer coverage and the CLI.

Use the [WebGL 2 switch](http://127.0.0.1:8000/highline.html?backend=webgl2) to replay the same build with the original backend. The query also works on the viewer. To check a module set before compiling, pass `--plan` and inspect `webgpu_unsupported`. A nonempty array names all modules requiring the WebGL path. Their effects stay active and the unused WebGPU host and shader strings are omitted.

## Embed the SDK

```js
import {createEngine} from "./highline.mjs";

const canvas = document.querySelector("canvas");
const engine = await createEngine(canvas, 0, {backend: "auto"});
console.log(engine.backend, engine.fallbackReason, engine.device.name);
engine.draw(0);
```

In a `webgpu` SDK, the default is `auto`. This prefers an available hardware adapter. If the graphics API is absent, a device request fails, a feature requires WebGL 2, or a pipeline fails to compile before the canvas is acquired, the SDK tries WebGL 2 and reports a reason. Explicit `webgpu` requires that backend and permits software adapters for testing. Explicit `webgl2` avoids a WebGPU adapter request. The active renderer stays with a canvas for its lifetime. Use a fresh canvas to change APIs. Always call `engine.dispose()` when finished.

A lost device after startup is a different failure. The standalone player offers a restart in WebGL 2. In an SDK host, create a fresh engine and canvas and restore a [checkpoint](checkpoint.md) if the game supports one. Shader startup fallback cannot preserve in-flight GPU work. A browser without an available WebGL 2 context or suitable WebGPU device cannot draw this build.

The [optional SDK renderer guard](../benchmarks/Surface/recovery.md) handles canvas replacement, bounded recovery and pressure signals. Enable it with `--renderer-guard --sdk game.mjs` and use `createGuardedEngine`. The host supplies callbacks to save game state and remount resources.

## How a frame is submitted

* Rust emits the [frame layout and numeric GPU commands](../src/gpu.rs). The browser [host](../web/webgpu.js) reuses the 48-byte vertex and 80-byte instance streams. Each indexed draw can specify a first instance and index offset, including a subrange of a resident virtual mesh. The optional [GPU geometry path](gpu_geometry.md) also uses compute shaders and indexed indirect draws.
* [Geometry](../web/gpu/geometry.wgsl) writes base color, normals, roughness, metalness, object ID, emissive intensity and depth. The clip transform converts the engine’s depth convention to the WebGPU depth range. Material arrays use prefiltered mip levels generated on the device. The [texture streamer](texture_stream.md) adds an on-demand texture atlas with a resident fallback.
* [Terrain](../web/gpu/terrain.wgsl) blends near triplanar rock, slope cover, paths, wet gravel, snow, sandstone bands and a distant projection. [Vegetation](../web/gpu/flora.wgsl) uses generated mip chains and the same branch cutouts in material, depth and shadow draws. [Aurora](../web/gpu/aurora.wgsl) evaluates the polar sky in the camera, water and metal reflections.
* [Visibility-buffer shading](visibility_buffer.md) optionally rasterizes the identities of opaque streamed page triangles. It reconstructs materials once per surviving pixel before ordinary geometry continues. [Hierarchical depth culling](gpu_geometry.md) can reject hidden page placements before rasterization.
* [Lighting](../web/gpu/lighting.wgsl) reconstructs visible positions, tests static and moving sun shadows, samples [cached fine shadow pages](shadow_pages.md#compare-the-browser-backends) when enabled, walks the same tiled local-light masks as the OpenGL path and shades in linear HDR. It supports point lights, spotlights, atmospheric extinction, a local [radiance field](radiance.md) and optional sky photographs.
* [Surface lighting](surface_cache.md) can relight captured geometry, trace screen probes, reproject and filter their history, and supply missed reflection rays from outside the screen. The same Rust pass planner drives both GLSL and WGSL. The [lighting atlas](../web/gpu/card_light.wgsl) retains unchanged texels on a local light edit.
* [Composition](../web/gpu/compose.wgsl) combines lighting with optional [screen-space reflections and indirect lighting](reflections.md). The [temporal pass](../web/gpu/temporal.wgsl) supports same-size antialiasing and [display-resolution reconstruction](upscale.md). The spatial path can smooth edges. Optional bloom uses a quarter-size target. The [display pass](../web/gpu/present.wgsl) applies focus, sharpening, exposure, filmic tone mapping, contrast, saturation, selection outlines and debug views.
* A normal frame uses one command buffer and a single graphics queue submission. No CPU readback is needed to play. The optional profiler maps small timing results asynchronously. The regression tests explicitly copy pixels to validate the image.
* Optional passes cover [area lights](local_lighting.md), [layered surfaces](surfaces.md), [transmission](transmission.md), [the camera meter and cinematic lens](exposure.md), planar reflections, ocean waves, [weather](weather.md) and [aerial perspective](air_and_foliage.md). The [Neon Run demo](../examples/neon/README.md) also uses a custom WebGPU tyre spray pass.

In the [gallery](https://happycatkitten.github.io/Schwartz/), choose a renderer above any live tour. The player remembers that choice between scenes. The [browser measurements](../benchmarks/WebGPU/README.md) compare the same eight moving and stationary views per film on both APIs. Individual pixels can differ around material edges, fine vegetation and bright highlights. The terrain and spatial edge filters can give different results. A faster backend in one scene may be slower in another.
