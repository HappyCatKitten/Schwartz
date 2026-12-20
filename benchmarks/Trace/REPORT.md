# 08.3 · Off-screen triangle queries

[query.mjs](query.mjs) compares the same engine API on two paths. WebGPU runs a WGSL compute shader. The WebGL 2 build calls the Rust traversal through WebAssembly on the CPU. The benchmark measures nearest intersections with static, opaque triangles. It does not measure rendered frame rate, dynamic geometry updates or lighting quality.

## Reproduce

From the repository root, use the [engine build prerequisites](../../README.md), Node 20 or newer, [Playwright with Chromium](../../tests/showcase/README.md) and a Vulkan-capable GPU. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` for installations outside the normal search path. The optional [diagnostic](diagram.mjs) uses FFmpeg with the `drawtext` filter.

```sh
mkdir -p dist/trace
run=$(mktemp -d dist/trace/run.XXXXXXXX)
python3 build.py --compact --modules triangle_trace --sdk "$run/query.mjs" --sdk-only
node benchmarks/Trace/query.mjs --sdk "$run/query.mjs" --hardware --out "$run/results"
node benchmarks/Trace/diagram.mjs "$run/results" "$run/corridor.png"
```

By default the harness launches a fresh browser three times per path, alternating the order. For a smoke test add `--runs 1`. Omit `--hardware` for a software-renderer check. For offline reference generation alone, run `node benchmarks/Trace/query.mjs --oracle-only --out "$run/reference"`. Each invocation needs unused output filenames.

## Reference and acceptance

All paths read the same Float32 vertices and rays. Node tests every retained triangle in Float64. It solves the ray-plane equation, then projects along the largest component of the triangle normal to solve for barycentric coordinates. There is no spatial index in the reference. The default inputs exercise 77,194,689 ray-triangle pairs.

- The corridor has a 2 m doorway, solid jambs, a lintel, a back wall, 31.25 mm posts and overlapping solids. Rays reach behind the viewer and beyond the side of the view. Paired probes pass 61 µm to either side of a post edge.
- Boundary cases include shared edges and vertices, coincident and separated faces, a sub-millimetre sliver, large negative coordinates, both interval endpoints, signed zero, non-unit directions and a ray clipped one Float32 step short. Twenty-six hand-checked probes span the corridor and boundary sets.
- The [Orbiter model](../../examples/agent/orbiter.glb) supplies ten indexed primitives and 59,744 authored triangles. Five views use 16 × 16 seeded directions each. The reader requires baked coordinates. It preserves source face IDs, node ownership and material IDs. The reference skips 512 zero-area triangles.

A missed intersection, false hit, incorrect nearest face, wrong owner or material, inconsistent reordered triangle index, invalid interval or nonfinite output fails the run. Only faces tied within `64 × Number.EPSILON × max(1, |t|)` in Float64 are interchangeable. The absolute parameter error must stay within `64 × 2⁻²³ × (1 + |t|)`. Multiplying by direction length gives distance error in metres. The harness also checks unit winding normals within 0.1°, barycentric bounds, reconstructed positions, node visits and triangle test counts. Exact thresholds and individual failures appear in `report.json`.

A separate contract check rejects 20 malformed inputs and confirms that a known hit survives each rejection. Clearing the tree or replacing it with degenerate geometry must leave only a 16-byte header and produce misses.

## Measurement

Each untimed correctness call records the actual compute dispatch, queue submission and mapped readback or the Wasm export calls. Timings use the uninstrumented engine. A batch repeats the scene's rays in order up to 8,192 queries, with 256 KiB of input and 384 KiB of output. Each launch warms up five batches per scene and measures 24 serial, awaited `traceRays` calls. Wall time includes transfer, traversal and return to JS, including GPU readback where applicable. Geometry setup, comparison, rendering and explicit queue drains are outside those samples. Quantiles use nearest rank.

## Three launches on AMD RDNA 2

The [raw results](report.json) cover three fresh browser launches per backend, 72 timed batches per input and backend. Setup is the median across launches. Batch columns use all 72 timings.

Chromium 155.0.8059.40 reported AMD RDNA 2 on WebGPU and AMD Radeon Graphics on RADV Rembrandt through ANGLE on WebGL 2. The compact SDK was 147,002 bytes, SHA-256 `ef59d0487fcbd34a57ade82fba461b899b859a807f1865dc98510419c236478e`.

Both paths agreed with all 7,339 ray classifications and nearest-face checks. Each returned 6,092 hits and 1,247 misses. The WebGPU dispatches used 95, 1 and 20 workgroups for the three correctness batches, respectively. The CPU path called `trace_mesh_batch` once per batch.

| Input | Rays | Hits | GPU error p95 / max (µm) | CPU error p95 / max (µm) |
| --- | ---: | ---: | ---: | ---: |
| Corridor | 6,042 | 5,757 | 0.654 / 1.747 | 0.227 / 0.475 |
| Boundary | 17 | 14 | 0 / 0 | 0 / 0 |
| Orbiter | 1,280 | 321 | 0.543 / 3.847 | 0.209 / 0.238 |

Orbiter ray 1,112 exposed two interior hits separated by about 2.90 nm. Both distances round to the same Float32 value, but the faces have different materials. Comparing residual distances at a common nearby point recovered the nearer face, 39,314, without changing the reference tolerance.

| Input | Retained triangles | Nodes | Packed bytes | Mean visits / ray | Triangle tests / exhaustive tests |
| --- | ---: | ---: | ---: | ---: | ---: |
| Corridor | 228 | 129 | 18,736 | 24.14 | 69,735 / 1,377,576 |
| Boundary | 9 | 5 | 752 | 4.65 | 87 / 153 |
| Orbiter | 59,232 | 28,205 | 4,693,424 | 42.19 | 21,617 / 75,816,960 |

Packed bytes count the 16-byte header, 32 bytes per node and 64 bytes per retained triangle. Process memory, temporary allocations and device driver overhead are separate. Traversal counts matched across the two paths on this run.

| Input | GPU setup (ms) | CPU setup (ms) | GPU batch median / p95 (ms) | CPU batch median / p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Corridor | 0.945 | 0.905 | 3.635 / 4.115 | 11.415 / 12.785 |
| Boundary | 0.125 | 0.045 | 3.565 / 3.955 | 3.825 / 7.195 |
| Orbiter | 90.175 | 87.800 | 3.590 / 5.815 | 21.085 / 24.420 |

Setup measures the synchronous `setTraceGeometry` call. Orbiter's hierarchy tested 0.0285% of the exhaustive triangle pairs. The timings still include work such as memory transfer and CPU validation, so that fraction alone cannot predict latency.

## Repeat with other meshes

The [same asset-free SDK](models.json) was reused on the three other [model reuse](../../docs/reuse.md) inputs. Each came from a pre-transformed static GLB passed to the command above with `--model <path.glb>`. The five cameras are generated from each model's extents. Counts below cover each model's own rays once. The repeated corridor and boundary checks do not inflate those counts. The CPU column runs WebAssembly while the renderer uses WebGL 2.

| Input | Retained triangles | Model hits / rays | Wrong hits, misses or IDs | WebGPU max error (µm) | CPU max error (µm) | Median WebGPU batch (ms) | Median CPU batch (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Truck | 11,578 | 491 / 1,280 | 0 | 1.511 | 0.473 | 3.640 | 8.845 |
| Robot | 5,674 | 487 / 1,280 | 0 | 0.898 | 0.237 | 4.490 | 7.675 |
| Boat | 3,104 | 168 / 1,280 | 0 | 3.611 | 0.952 | 3.545 | 5.345 |
| Orbiter | 59,232 | 321 / 1,280 | 0 | 3.847 | 0.238 | 3.590 | 21.085 |

A further WebGPU-only pass (`--model-grid 40 --runs 1 --webgpu-only`) checked 8,000 orbiter rays, including 1,981 hits, with no disagreements. A query batch includes a CPU readback. A reflection in the renderer stays on the GPU. Neither timing is a displayed frame rate. The alternative model files are external inputs, excluded from this repository.

[Lifecycle tests](../../tests/showcase/ray_lifecycle.mjs) cover in-flight replacement, transfer-buffer aliases, clearing, failed level loads, batch boundaries up to 131,072 rays and disposal on both backends. Run the tests on both a minimal SDK and one with `levels,surface_cache,triangle_trace`.

![Corridor depth reference with the hardware and Wasm results, and two absolute error maps](corridor.png)


## Inspect the evidence

`report.json` includes the SDK and model hashes, source geometry counts, tolerances, device and browser identities, traversal counters, errors by distance, raw timings and per-launch output hashes. Each `*-reference.json.gz` row records the case, label, ray and acceptable nearest intersections. The compressed `*-rays.f32.gz` and `*-hits.f32.gz` files preserve all input and result bits. Repeated launches of the same backend must return identical hit bytes.

The PNG compares the 4,992 corridor grid rays, including the doorway and rail, on a common distance scale. Its error statistics cover that grid only. The table above includes the additional off-screen and targeted corridor probes.
