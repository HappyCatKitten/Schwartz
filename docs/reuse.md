# Using the renderer on another model

The engine chooses detail from projected size and distance, then caches data by page and placement. No model names, camera paths or project IDs are part of that choice. Geometry pages are an asset format. A GLB needs a one-time cook before it can stream. If you already have page pairs, you can reuse one SDK across all of them.

For a small prop, start with the regular [model loader](../src/model.rs). Consider streaming if you need to show a useful shape before a full download finishes, reuse a detailed scan many times, or cap memory in a large world. Compare it to a conventional mesh at your actual camera distances. An archive can exceed the size of the original by a wide margin.

## One build, four models

We used one compact SDK with no bundled assets on an AMD RDNA 2 device. We supplied each model over HTTP byte ranges, waited for all details to settle and then swept the same small yaw offset around its generated camera. The two WebGPU passes differ only in `setGeometryResidency(false)` versus `true`. Each includes the first upload and seven more frames.

| Model | First draw → full triangles | Archive start → all bytes | Geometry table bytes sent to GPU over eight frames | Changed pixels |
|---|---:|---:|---:|---:|
| Lower Sector truck | 6,288 → 11,578 | 247,205 → 1,405,455 | 16,128 → 2,144 | 0 |
| Lower Sector robot | 3,466 → 5,674 | 126,717 → 577,837 | 7,936 → 1,120 | 0 |
| OceanResearch boat | 2,554 → 3,104 | 117,389 → 422,174 | 4,864 → 736 | 0 |
| Orbiter | 46,740 → 59,232 | 2,624,501 → 21,217,299 | 112,384 → 14,176 | 0 |

All 10,616,832 matched WebGPU pixel positions agreed, including alpha. Both launches also drew all four meshes on WebGL 2, where this GPU table switch is unavailable. The [measured counters](../benchmarks/Hierarchy/models.json) include camera positions, archive digests, draw counts, memory and readback hashes. The boat measurements use a local export. Only the results are published here.

**Scope of the saving.** Reuse saved 85–87% of table traffic with stable demand. That says nothing about total GPU time or frame rate. The render still needs the actual vertex and index data. A cut or a newly resident page can force a table update. The size column excludes the separate proxy level, materials and textures. These runs deliberately ask for full detail (`errorPx: 0`) to isolate reuse. Ordinary streaming uses nonzero error and prefetch budgets. See [hierarchy](clusters.md), [delivery](delivery.md) and [the visual comparisons](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/balloons).

## Try a different asset

Use a fresh destination and run from the project root. Supply the path of a static model after `--model`. The included orbiter has 512 collapsed triangles so this example opts in to removing those faces. The default cook rejects them. This switch keeps seams and UVs, unlike `--weld`. It leaves the source file untouched.

```sh
mkdir -p dist
cargo run --release --example cluster_bench --features clusters,models,levels -- \
  --model examples/agent/orbiter.glb --bounded --compact --drop-collapsed \
  --audit-all --out dist/orbiter.scmesh --proxy dist/orbiter.scw
python3 build.py --compact --modules webgpu,levels,partition,geometry_residency,geometry_views,material_tiles,stream_budget,delivery \
  --sdk-only --sdk dist/stream.mjs --report dist/stream.json
node tests/model_reuse.mjs dist/stream.mjs dist/readbacks dist/orbiter
```

Repeat only the cook for each additional asset. Pass more unique prefixes after `dist/orbiter` to exercise them in the same process. This diagnostic expects static meshes that fit a 512-page, 64 MiB pool with at most 1,048,576 visible triangles. It checks convergence, range reads and active GPU traversal, then writes RGBA hashes and lossless root and detail frames. The test needs Node 22.2 or newer, Playwright and a Chromium browser with hardware WebGPU and WebGL 2. Set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` to override the executable and Playwright entry point.

## Leave out unused features

`node tests/streaming_modules.mjs` builds three independent SDKs and verifies which APIs actually ship. These sizes describe this build with the compact profile and Wasm target. The SDK already embeds compressed Wasm. Count only the last column for the single-file distribution.

| Requested modules | Modules with dependencies | Wasm bytes | SDK bytes |
|---|---:|---:|---:|
| `webgpu,levels` | 6 | 135,390 | 127,480 |
| Add `material_tiles` | 8 | 255,983 | 213,364 |
| Full test command above | 17 | 584,405 | 452,878 |

Choose from the [module list](modules.md). A game that only needs virtual geometry can omit the tiled material, delivery and partition modules in the diagnostic build. Material maps need their own [texture cook](texture_stream.md), rigid copies need placement data and skeletal animation uses a separate path. Reusing the engine does not make an Unreal project, material graph or gameplay script a directly loadable mesh.
