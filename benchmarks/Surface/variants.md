# Cook only the materials a fixed level can reach

Use `--fixed-level` when a game keeps the same scene, mesh styles and texture
assignments throughout play. The ordinary SDK keeps the full supplied palette
for editors, level replacement and dynamic content. Existing builds keep this
default.

```sh
python3 build.py --level workshop.scw --materials workshop.json \
  --modules webgpu,textures,shadows --fixed-level --plan
```

The build validates the complete graph, including dormant branches. It collects
all actor references, including hidden actors, and checks every vertex in each
referenced mesh. It then regenerates GLSL and WGSL from the reachable styles.
Only those styles can request derivative inputs, noise helpers or layered
surface resources. Undefined positive styles retain the existing wear path.

The packer preserves the authored texture numbers in shader logic. It maps
retained colour and normal pairs into adjacent texture array layers at sample
time on WebGL2, WebGPU and desktop GL. The layer selection and generated shaders
participate in the Wasm cache key. With no references an explicitly selected
`textures` module can fall out of the graph along with its bindings, uploads and
files. Another module that requires it takes precedence. Terrain and other
systems that may generate material assignments keep the palette. External
mesh and partition attachments are rejected in fixed mode. Virtual textures
and UV surface packs have independent formats and budgets.

Inspect `fixed_level` in `--plan` or `--report` for retained and stripped styles,
texture indices and stripped modules. `webp_layers` counts individual WebP
files including sky maps. The SDK byte count includes the embedded level,
Wasm, browser code and assets.

## WebGPU pipeline lifetime

Each device owns a descriptor cache. Shader module and explicit layout handles
retain their object identity. Ordered render targets, vertex buffers and other
state participate in the key. Labels may differ. Concurrent requests share
one promise, failures can be retried, and disposal drops the cache.

The game prepares its selected common passes before the first frame. Optional
`transport_links` users can call `await engine.warmTransportLinks()` while
loading, before enabling the three diffuse transport pipelines. This leaves
their storage buffer unallocated until use. A synchronous first activation
without a warm-up is still supported. Re-enabling the feature can reuse the
same pipelines after discarding its storage. A WebGPU build with `profiling`
exposes `engine.pipelineStats()` with per-pipeline timings and hit counts.
Times measure host elapsed calls, including asynchronous waits. The promises
overlap and their durations must not be added.

## Reproduce

Run from the repository root with the usual Rust/Wasm toolchain. The tour
also needs Node and Playwright installed locally or provided via
`SCHWARTZ_PLAYWRIGHT`. Set `CHROME_BIN` to a Chromium-compatible executable
if needed. Each build command creates a new directory. Tour output must be
a fresh file.

```sh
python3 tests/material_variants.py --build
python3 tests/material_graph.py --build
node tests/pipeline_cache.mjs

python3 benchmarks/Surface/variant_build.py out/variants
node benchmarks/Surface/variant_tour.mjs --hardware --webgl \
  --before out/variants/before.mjs --after out/variants/after.mjs \
  --out out/variants/tour.json

python3 benchmarks/Surface/variant_build.py out/backdrop --backdrop
node benchmarks/Surface/variant_tour.mjs --hardware --webgl --frames 24 \
  --before out/backdrop/before.mjs --after out/backdrop/after.mjs \
  --out out/backdrop/tour.json
```

The fixture adds a deliberately unused style 31 to Dynamo's six active styles
and requests all seven texture pairs. The ordinary Dynamo demo does not need
that extra palette. The second fixture explicitly assigns layer 6 to the
backdrop. Both use the same camera, geometry and authoring data within each
pair. The build tool compares the current dynamic host to its fixed cook.

## Recorded trials

[Hardware results and SDK digests](variant-results.json) cover one run per
case on AMD Radeon Graphics with Chromium 155. The first pair used the
pre-specialization host and the first implementation of the fixed cook, based
on the graph compiler and BRDF changes. The partial palette pair used the
descriptor cache on both sides. These trials preceded layered surface
integration. Rebuilding newer code may change the SDK digests and sizes.

| Dynamo fixture | Before | Fixed |
| --- | ---: | ---: |
| Graph branches shipped | 7 | 6 |
| Texture files | 14 | 0 |
| Wasm bytes | 130,517 | 125,421 |
| SDK bytes | 5,831,305 | 1,261,843 |
| WebGPU pipelines created | 11 | 10 |
| WebGPU initialization in ms | 254.045 | 134.160 |
| WebGPU warm 120 frames in ms | 170.075 | 189.340 |
| WebGL2 initialization in ms | 209.830 | 77.950 |
| Backdrop texture files | 14 | 2 |
| Backdrop SDK bytes | 5,834,083 | 2,148,419 |

The small renderer-only check shipped just culling, geometry, renderer and
scene. It measured 93,692 Wasm bytes and a 72,389-byte compact SDK. The
test pins module dependencies, byte ceilings and the absence of the optional
WebGPU cache and profiler.

Each SDK runs in a fresh headless browser at 960 × 540. The harness disables
the browser shader disk cache. Driver caches may persist. Startup starts
after JavaScript import and includes engine construction, Wasm, textures and
shader preparation. The scripted camera, quality tiers and temporal AA repeat
twice. The queue drains every eight frames, without display synchronization or
timed readbacks. First and warm WebGPU tours bound the same pipeline identities
and created zero additional pipelines on both builds. The removed pipeline
generated mipmaps for the unused palette. The Dynamo tour itself had zero
cache hits. The separate host test verifies descriptor reuse across four
off/on cycles for optional transport links.

After the tours a reset frame with temporal AA disabled produced identical
SHA-256 digests of the final colour and material/ID attachments within each
backend, including the backdrop remap. This tests one sampled pose. WebGL2
checks image output only. Pipeline creation instrumentation applies to WebGPU.
No new WebGPU creation calls occurred during the warm tour. Other driver
stalls remain possible. The measured warm run was slower on the fixed build,
so these samples support a size and startup comparison only.

## Cross-scene checks

The [before and after gallery](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/fixed-highline) shows matching images and different SDK sizes. [Raw build reports, browser measurements and hashes](variant-scenes.json) include the complete array selection for every build. These checks cover one renderer on AMD RDNA 2 through two browser APIs. No hardware extrapolation is intended.

| Test | Palette slots retained | SDK bytes | Gzip bytes | WebGPU startup in ms | 120 warm frames in ms |
| --- | --- | ---: | ---: | ---: | ---: |
| Highline with test palette | 3 | 4,782,839 → 580,809 | 3,583,464 → 400,358 | 182 → 99 | 114 → 117 |
| Beacon Pier | 0–6 | 5,701,458 → 5,701,458 | 4,252,486 → 4,252,486 | 846 → 788 | 424 → 500 |
| Dynamo with test palette | none | 5,831,305 → 1,261,843 | 4,077,830 → 620,197 | 215 → 107 | 167 → 172 |
| Dynamo with two textures | 2 and 6 | 5,834,031 → 3,287,631 | 4,082,824 → 2,155,245 | 211 → 176 | 203 → 203 |

The two complete game manifests keep their declared modules and add WebGPU, profiling and the test palette if missing. Highline ordinarily has no texture array. Using that original recipe is smaller than adding the full array and trimming it. Beacon Pier includes terrain, so the builder keeps every layer. Its SDK hashes match exactly, despite a 76 ms difference in total warm time. Startup and warm measurements are single runs and fluctuate. Pipeline creation during the warm tour was zero in every WebGPU case.

All four pairs produced the same colour and material hashes **within each backend** at the final test pose. They cover scenes with generated surfaces, a sparse remap, and levels with and without terrain. Arbitrary future material assignments are outside the fixed-level contract. The SDK file includes the level, selected assets, JavaScript and Wasm. In Highline raw Wasm grew from 179,087 to 179,135 bytes. Most of the saving comes from excluding unreachable texture images. The gzip figures use level 6 with a zero timestamp. Actual network bytes depend on server compression and caching.

```sh
ROOT=dist/variant-check
python3 benchmarks/Surface/variant_build.py "$ROOT/dynamo"
python3 benchmarks/Surface/variant_build.py "$ROOT/sparse" --sparse
python3 benchmarks/Surface/variant_games.py "$ROOT"
for name in dynamo sparse highline pier
do
  dir="$ROOT/$name"
  node benchmarks/Surface/variant_tour.mjs --hardware --webgl \
    --before "$dir/before.mjs" --after "$dir/after.mjs" \
    --out "$dir/capture.json" --images "$dir/images"
done
python3 benchmarks/Surface/variant_report.py "$ROOT" > "$ROOT/results.json"
```

The visual fixture is a test of a particular reachability decision. Use the same input level on the two sides. The launcher's status display and other UI do not appear in the raw colour captures. The optional image export takes place after timing and reverses the WebGL scanline order or WebGPU's BGRA channel order where appropriate.
