# Hierarchical screen-space reflections

Thin lamps, grilles and bright wires can fall between distant samples in the regular [reflection tracer](reflections.md). The optional `hierarchical_reflections` module adds a more precise WebGPU search for these features. It includes `reflections` and `webgpu` and starts disabled. The ordinary `reflections` build keeps its original shader and buffer layout.

```sh
python3 build.py --compact --modules hierarchical_reflections --sdk-only --sdk dist/mirror.mjs
```

```js
import {createEngine} from "./mirror.mjs";
const engine = await createEngine(canvas, 0, {backend: "webgpu"});
engine.quality = 2;
engine.setHierarchicalReflections(true);
engine.draw(0);
console.log(engine.hierarchicalReflectionStats());
```

Set `engine.setHierarchicalReflections(false)` to release the hierarchy and return to the regular tracer. WebGL 2 keeps its existing tracer, including when the same SDK selects WebGL automatically. At Low and Medium quality, screen tracing stays off on both backends. Diagnostic views skip hierarchy construction.

## What changes

Try [Afterimage](https://happycatkitten.github.io/Schwartz/#upgrades/14). The platform clock gives a visible reference directly above its reflection. [Rebuild the test](../examples/afterimage/) to replay the same camera path with each method.

The [reduction shader](../web/gpu/reflection_depth.wgsl) reads the current opaque depth after geometry and material resolution. Two compute dispatches build six levels covering 2, 4, 8, 16, 32 and 64 pixels per side. Each cell stores the nearest depth of all its children. The independent [geometry occlusion test](gpu_geometry.md) uses earlier occluders and needs the farthest depth instead. Neither pyramid can substitute for the other.

The [ray walk](../web/gpu/reflection_trace.wgsl) projects travel into pixels. At each cell it finds the first exit along either axis. When the ray stays closer to the camera than the nearest depth in that cell, it can advance to the exit and try a larger cell. Otherwise the search descends toward individual pixels. A hit requires a crossing in the original depth buffer. At a large depth jump, the visible surface's tangent plane bounds the acceptable penetration at the pixel edge. This helps keep a thin emitter from spreading to the next pixel.

High budgets 44 traversal iterations and Ultra budgets 68. Both use the regular search for a segment of 24 pixels or less, a ray toward the camera or perceptual roughness of 0.30 or higher. These cases are less likely to recover a distinct narrow feature at distance. A ray that stays inside its starting silhouette or exhausts the traversal budget also falls back to the regular search. The normal, range and border fades, roughness filter and material response remain shared. Unresolved regions continue to use any available reflection maps, moving probes, scene-space cards or environment lighting. Hidden surfaces and objects outside the view still need those sources.

## Budget and counters

The [host](../web/reflection-depth.js) performs no CPU readback. Each 64 × 64 block requires 1,365 floats, including the final level. The last row and column of blocks include padding. For an internal target of 1,920 × 1,080, the 30 × 17 blocks cost 2,784,600 bytes. A four-byte placeholder selects the classic path when the hierarchy is inactive. If the device storage limit would be exceeded, rendering continues with this placeholder.

| `engine.hierarchicalReflectionStats()` field | Meaning |
| --- | --- |
| `supported`, `enabled`, `active` | Path available, requested on it, hierarchy in use |
| `reason` | Why the hierarchy is inactive, or null |
| `width`, `height`, `levels` | Internal source dimensions and reduction count |
| `frames` | Cumulative hierarchy builds |
| `workspaceBytes`, `allocatedBytes` | Hierarchy bytes and total GPU buffer allocation including the placeholder |

## Reproduce the comparison

The [test](../tests/hierarchical_reflections.mjs) builds an SDK and runs a controlled scene in Playwright. Set `SCHWARTZ_PLAYWRIGHT` to a local Playwright module and `CHROME_BIN` to a Chromium browser when needed. Omit `--hardware` for SwiftShader. The optional saved PNGs use the same fixed HDR display transform in both modes.

```sh
node tests/hierarchical_reflections.mjs --hardware --timings --save=dist/reflection-comparison
```

The camera sees twelve emissive strips projecting to one or two pixels at a distance of 24 metres. A test shader intersects the reflected ray with the known lamp plane and checks the directly visible emitter at that position. It separately calls the production tracer. The table counts a screen hit above confidence 0.05 as accepted. A recovered lamp must also match the independent plane test. These are measurements from Brave on AMD RDNA 2 at 768 × 432, High quality, without temporal accumulation.

| Floor mirror | Regular search | Hierarchical search |
| --- | ---: | ---: |
| Eligible rays | 140,278 | 140,278 |
| Accepted / rejected | 1,124 / 139,154 | 6,788 / 133,490 |
| Recovered lamp pixels out of 6,788 | 490 | 6,788 |
| Extra lamp hits outside the plane test | 634 | 0 |
| Mean HDR red at expected lamp pixels | 0.360 | 4.617 |

With a foreground blocker the new search recovered 5,272 of 5,324 expected lamp pixels and picked up six extras. With the lamps removed, both searches rejected all 140,278 floor rays. Other cases include left and right mirrors, oblique viewpoints, wider strips, finite HDR checks, runtime fallback, a 1.75 device scale factor and resolution changes. Five additional odd-sized depth patterns exercise all 245,700 stored minima against a CPU reference, including a 1 × 1 target and a 1,025 × 577 target.

### GPU cost

Use `--timings` on an adapter supporting timestamp queries. Timestamps bracket the reduction and full reflection resolve over 21 repeats of the same view. They exclude geometry, source lighting, readback and presentation. In three launches on the same machine, the median of those run medians was 1.03 ms for the regular floor view and 1.60 ms for the hierarchical view. Hardware clocks varied noticeably between runs. The added search trades GPU time for detail.

For an additional scene check, the two night views in the [Lower Sector lighting test](../tests/local_lighting_webgpu.mjs) were frozen at 960 × 540 and the same lighting buffers resolved with each search. The street view accepted 124,459 rays with the regular search and 141,070 with the new search. The bridge accepted 147,311 and 145,608 respectively. Turning the hierarchy off reproduced both original HDR images exactly. Median GPU times for the two resolves were approximately 2.57 and 3.05 ms on the street and 3.21 and 3.37 ms on the bridge. A higher accepted count alone does not establish accuracy on these scene views. The controlled lamp test above provides an independent reference.
