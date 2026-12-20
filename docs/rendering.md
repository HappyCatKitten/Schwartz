# Schwartz rendering guide

[Rendering quality report](https://happycatkitten.github.io/Schwartz/extras/quality.html) · [Packaged UnrealGame and Schwartz frames](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair) · [Input and camera checks](../benchmarks/Parity/README.md)

Schwartz implements these rendering techniques in Rust, WebAssembly, GLSL and WGSL. The browser players run locally. A build can include only the [modules](modules.md) it uses. The comparisons below describe specific tested capabilities. Overall visual quality, scalability and speed relative to Unreal Engine remain unmeasured.

| Area | Try it in a browser | Start reading |
| --- | --- | --- |
| Global illumination and reflections | [Move a shutter behind the camera](https://happycatkitten.github.io/Schwartz/#demo/lightwell/50) · [Light the front of a backlit globe](https://happycatkitten.github.io/Schwartz/#upgrades/13) | [Surface cache](surface_cache.md) · [Multi-bounce solve](radiosity.md) |
| Virtualized geometry | [Inspect streamed cliffs](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/pages/3/11.5) · [GPU traversal](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/2/5/traversal) | [Hierarchy cooker](clusters.md) · [Selection and streaming](gpu_geometry.md) |
| GPU shaders | [Compare fine shadows](https://happycatkitten.github.io/Schwartz/#upgrades/12) · [Watch the station clock in reflection](https://happycatkitten.github.io/Schwartz/#upgrades/14) · [Trace fine edges in Lower Sector](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/rain/hierarchical) | [WebGPU shaders](../web/gpu/) · [OpenGL shaders](../shaders/) |
| Rendering pipeline | [Run a tour on both renderers](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) | [Rust pass order](../src/render.rs) · [WebGPU resource lifetimes](render_graph.md) |

Use the renderer menu above a live tour to select WebGPU or WebGL 2. In Lower Sector and Smuggler’s Cove press **R** to inspect effects. If WebGPU is unavailable, Auto selects WebGL 2. WebGPU-only options stay hidden.

## Global illumination and reflections

[Epic’s Lumen overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/lumen-technical-details-in-unreal-engine) describes screen traces, a surface cache and fallback tracing using signed distance fields or hardware ray tracing.

In Schwartz, a screen probe first searches visible pixels. On a miss, the GPU follows the ray through an [unsigned distance grid](card_cook.md), then checks a projected surface. Small panels receive extra sampling with [emitter guides](card_guides.md). [Moving boxes](card_occluders.md) can interrupt those rays. A separate [CPU radiance field](radiance.md) supplies low-frequency lighting in selected scenes. Glossy reflections also use the screen, local HDR captures and world-space fallback. WebGPU optionally walks a [depth hierarchy](hierarchical_reflections.md) to recover fine detail.

The [adaptive gather](adaptive_probes.md) adds a probe in a tile when a thin foreground receiver falls between samples. [Try the rails](https://happycatkitten.github.io/Schwartz/#upgrades/15). It recovered ten unlit rails in the test. In two imported street views the mean error relative to a denser gather fell about 5%, with more bright outliers.

For stationary geometry and changing lamps, [cached ray hits](transport_links.md) can update several diffuse transfers in the same frame. [Compare an orbiting lamp in motion](https://happycatkitten.github.io/Schwartz/#upgrades/16) or open [Lower Sector with cached lighting](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/day/links/2), press **R** and switch **Test light** between amber and cyan. WebGPU shows the cache status and allocated memory. WebGL 2 recomputes the transfers over multiple frames.

The Lower Sector capture stores a [second projection](layered_cards.md) in 15,000 cells. [Compare coverage and final lighting](https://happycatkitten.github.io/Schwartz/#upgrades/19). The improvement is clearest where opposing faces share a cell. [Horizon contact shading](https://happycatkitten.github.io/Schwartz/#upgrades/18) uses the visible depth buffer to calculate short-range occlusion independently.

**Scope.** The surface capture covers a bounded volume. Even two projections can miss thin edges and overlapping geometry. Dynamic occluders are limited to eight opaque boxes. Changes to visibility can invalidate the ray hits. There is no hardware triangle-ray path or continuously rebuilt city-scale lighting scene.

## Virtualized geometry

[Bringing another model into Schwartz](reuse.md) explains what the renderer can reuse, which assets to cook and how to measure the trade-offs with your own camera.

[Epic’s Nanite overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-virtualized-geometry-in-unreal-engine) describes hierarchical groups of triangles, view-dependent selection and data streaming.

Schwartz builds its own [mesh archives](virtual_geometry.md). Coarse geometry remains visible while finer pages arrive. The WebGPU path can test visibility and projected error, reject occluded detail using hierarchical depth, walk a catalog and return a bounded request list. The host still schedules downloads and maintains the cache. [Visibility-buffer shading](visibility_buffer.md) identifies the visible triangle before computing its material. The [hybrid rasterizer](microtriangles.md) also experiments with GPU compute for tiny triangles. It was slower than hardware rasterization in the measured cases and remains optional.

**Scope.** The Cove demo streams four rock meshes across 30 placements and [two patches of sand](https://happycatkitten.github.io/Schwartz/#upgrades/17). The surrounding scene uses conventional detail tiers. The [sand meshes](../benchmarks/Hierarchy/README.md#dense-seams-in-sand) have dense texture seams. Each starts with a complete medium-detail fallback until its visible high-detail pages arrive. In the earlier four-mesh Compact test, [lossless encoding](clusters.md#lossless-page-compression) reduced mesh traffic from 8,275,852 to 5,499,717 bytes over eight views. GPU traversal brought that to 4,978,114 bytes. See [measurements and limitations](../benchmarks/Hierarchy/README.md#combined-delivery-results) for whole-scene totals.

## GPU shaders

[Epic’s shader development guide](https://dev.epicgames.com/documentation/en-us/unreal-engine/shader-development-in-unreal-engine) provides a reference for the scope of a general engine shader system. Schwartz compiles its own effect-specific programs. [Build checks](../tools/check_modules.py) exercise module selections and [SDK audits](../tools/audit.mjs) check that disabled programs and resources disappear. The GPU and GL paths share scene data and Rust rendering decisions.

**Scope.** The five tours work on both browser renderers. Compute-based geometry selection, finer screen tracing, [shadow feedback](shadow_pages.md) and graph allocation require WebGPU. Materials use the engine's supplied models. The SDK has no equivalent to a general-purpose Unreal material graph compiler.

## Rendering pipeline

[Epic’s Render Dependency Graph](https://dev.epicgames.com/documentation/en-us/unreal-engine/render-dependency-graph-in-unreal-engine) includes resource lifetime tracking, memory reuse and dependency validation. Schwartz's [optional graph](render_graph.md) records the passes from main lighting through display, determines which transient textures can share memory, and protects persistent history and explicitly pinned outputs. A four-layer glass test at 1920 × 1080 saved 32.63 MiB of nominal texture allocations. Driver memory usage and timing depend on the scene.

The compiler validates the version of each target required by a pass. It can skip unused work such as tracing glossy reflections while inspecting diffuse probes. Open [the memory test](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/2/day/graph) on WebGPU and press **R** to see how much memory **Reuse textures** saves at your resolution.

**Scope.** Geometry, shadow pages and surface updates run before this graph. The graph preserves the existing submission order. It does not schedule asynchronous compute queues or alias unrelated native heaps.

## Reading the evidence

- [Matched before and after frames](https://happycatkitten.github.io/Schwartz/#upgrades/1) change individual features in Schwartz.
- [Lower Sector trials](../benchmarks/Surface/transfers.md) measure the cost of additional light bounces, reuse of ray hits and temporary render targets across two quality profiles.
- [Browser benchmarks](../benchmarks/WebGPU/README.md) compare WebGPU with WebGL 2 on the same scenes. Results vary by tour, resolution and device.
- [Compare the two packaged reference views](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair) with the browser player. Both cameras align. Materials, exposure and lighting still differ, and these images cannot establish frame time. The [earlier editor captures](https://happycatkitten.github.io/Schwartz/#compare) have separate settings.
- The [conversion guide](unreal-conversion.md) explains how artwork and level data enter the engine. A converted level uses Schwartz's renderer and assets cooked for it.
