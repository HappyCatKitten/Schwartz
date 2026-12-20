# Graph hierarchy measurements

The [graph cooker](../../docs/clusters.md#graph-partitions-for-textured-scans) changes the offline partition and reduction stages. This comparison keeps the archive codec, page cache, renderer and source attributes fixed. Its two questions are how much geometry must arrive before drawing the first frame and how closely a budgeted cut follows the source surface.

## Reproduce

From the repository root with Python 3.11+ and the project Rust toolchain, run either command. The first uses only the generated terrain and checked-in Windward archives. The second adds six coastal scans from a [local Cove workspace](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove) with the near and cook stages complete.

```sh
python benchmarks/Hierarchy/run.py --all-samples
python benchmarks/Hierarchy/run.py --all-samples --cove "$cove" --out dist/coast.json
```

Omit `--all-samples` for a faster sampled check. [Recorded measurements](results.json) include input hashes, both root and leaf errors, and a count for every parent comparison. The script runs the [Rust benchmark](../../examples/cluster_bench.rs) twice per asset. The spatial cooker is the default. The other run adds `--graph`. Cook times are single runs and will vary with machine load.

## Equal budgets

The eye is two root radii along +Z and raised by 0.05 radii. All patches are eligible. The focal length is 720 px, page budget 512 and error threshold zero, so both algorithms fill the same triangle allowance as whole splits permit. Mean distance covers every triangle corner and centroid in both directions, measured against the closest triangle on the other surface. Distances are in local mesh units. Raw startup bytes include the directory and root page.

| Mesh | Triangle cap | Spatial startup | Graph startup | Spatial mean | Graph mean |
| --- | ---: | ---: | ---: | ---: | ---: |
| Generated 256² grid | 60,000 | 50,450 | 51,941 | 0.0148746 | 0.0136291 |
| Windward Headland | 120,000 | 293,708 | 228,905 | 0.0051709 | 0.0041428 |
| Windward Outcrop | 32,000 | 20,325 | 18,554 | 0.0004492 | 0.0004331 |
| Cliff 05 | 40,000 | 268,210 | 93,850 | 0.0054659 | 0.0044234 |
| Cliff 02 d | 40,000 | 239,375 | 111,126 | 0.0014574 | 0.0011184 |
| Cliff 04 | 40,000 | 329,042 | 117,186 | 0.0061671 | 0.0045490 |
| Rocks 03 | 40,000 | 642,534 | 129,297 | 0.0077823 | 0.0061059 |
| Sand 01 | 40,000 | 1,019,166 | 174,394 | 0.0010645 | 0.0007212 |
| Sand 04 | 65,536 | Page limit exceeded | 2,442,886 | — | 0.0012438 |

The grid and Windward use the compact codec with 768 triangles per leaf. Windward input comes from decoding all leaves of its existing archives. Cove uses lossless attributes and a limit of 4,096 triangles per leaf. The four streamed Cove meshes total 291,996 unique source triangles. At the same cap, each has lower mean and 95th-percentile error. Peak error increased on cliffs 02 d and 04. Coarser roots also have a cost. On Rocks 03 the first page shrank from 17,719 to 3,637 triangles and its mean distance rose from 0.0311 to 0.0597. The graph took roughly twice as long to cook, and the synthetic grid’s first draw grew by 1,491 bytes.

### Dense seams in sand

The [shoreline comparison](shore.md) revisits the five cameras below with a shared-buffer accounting fix, a finer Full profile and paired depth and motion diagnostics. The earlier capture data remains here for reference.

Sand 04 has 106,000 triangles in 12,427 attribute charts. Of its edges, 43,538 are geometrically continuous yet have independent attributes on each side. Only 538 half edges lack an unambiguous opposite. The default simplifier pins every attribute seam, so its root would exceed the 65,536-triangle page limit. With 8,784 paired seam contractions and the ordinary interior reductions, the graph produces a valid 47,422-triangle root. Even that root costs more bytes than the other four streamed roots together.

The optional [six-scan cook](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove) uses each sand object's existing medium mesh as a [complete fallback](../../docs/clusters.md#whole-object-fallbacks-for-dense-seams). The root is a separate copy of that geometry in the page archive. It works independently of the conventional mesh tier. A graph partition produces two exact detail pages. All visible children replace the root together. The cooker compares oriented triangles and all twelve vertex fields against each supplied level, including UV borders, material and mirrored tangent sign. It also checks material sets and rejects a sampled surface distance above 8% of the near bounding box half-diagonal to catch misaligned inputs.

Both [cooks](sand.json) use the lossless page codec with independent gzip level 7 streams. Root sizes include the directory. All four previous archive digests matched [the codec run](page_codec/results.json).

| Scan | Cook | Root triangles | Root bytes | All bytes |
|---|---|---:|---:|---:|
| Sand 01 | 63-page graph | 3,833 | 84,557 | 3,329,782 |
| Sand 01 | Medium + 2 leaves | 10,867 | 184,698 | 1,637,237 |
| Sand 04 | 63-page graph | 47,422 | 1,008,772 | 7,345,398 |
| Sand 04 | Medium + 2 leaves | 7,523 | 147,064 | 1,926,375 |

Nearest-surface distances sample every triangle corner and centroid in both directions. In local metres the mean, 95th percentile and sampled peak were 0.00292, 0.00793 and 0.02733 for Sand 01 and 0.01020, 0.02780 and 0.10870 for Sand 04. Peaks drive the split error. These are sample estimates. Detail can pop as silhouettes and shading change. The larger pages also increase the cost of a single upload. One Sand 04 leaf requires 1,016,600 compressed bytes and 3,509,028 bytes in GPU buffers. A single indivisible page may exceed the soft per-frame read budget.

The [close-up check](../../tests/showcase/cove_sand.mjs) used AMD RDNA 2, Full, 864 × 486, a fixed clock, 16 samples and the CPU request planner. Each value is whole-frame absolute RGB error averaged against the same conventional Full pose on an 8-bit scale. Pressure limits the page cache to just the six roots. Shadows and all other visible models contribute to the result.

| View | WebGPU pressure | WebGPU settled | WebGL 2 settled |
|---|---:|---:|---:|
| Lagoon | 7.0652 | 0.0148 | 0.0026 |
| Sand 01 by rowboat | 6.3430 | 0.0000 | 0.0000 |
| Sand 04 by surf | 1.7570 | 0.0000 | 0.0000 |
| Bay | 1.9672 | 0.0065 | 0.0076 |
| Tour at 21 s | 6.3193 | 0.0000 | 0.0000 |

Using the original Sand 01 graph alongside the Sand 04 fallback raised rowboat error under pressure to 16.14. The medium replacement cost 100,141 more startup bytes but cut total transfer over these five WebGPU poses from 9,240,023 to 7,547,478 bytes. The rowboat cut grew from 298,192 to 330,845 selected triangles.

The [eight-shot WebGL 2 test](../../tests/showcase/cove_geometry.mjs) at 864 × 405 measured 579,948 bytes for all six roots. Full downloaded 134,686,600 bytes at startup and 144,302,662 through the tour, versus 146,159,654 for conventional Full. Compact added detail beyond conventional medium meshes, downloading 61,446,193 and 68,381,045 bytes versus 60,866,245. Neither tour repeated a page request.

To reproduce, build the SDK with `--sand --webgpu` and host with `--geometry`. The [archive check](sand.py) recooks both policies in temporary storage and checks for stale dependencies. Run these from the repository root.

```sh
python benchmarks/Hierarchy/sand.py "$cove" --out dist/sand-archives.json
scene=dist/site/scenes/smugglers-cove
node tests/showcase/cove_sand.mjs --site "$scene" --hardware --save dist/sand-webgpu
node tests/showcase/cove_sand.mjs --site "$scene" --hardware --backend webgl2
node tests/showcase/cove_geometry.mjs --site "$scene" --hardware --width 864
node tests/showcase/cove_demand.mjs --site "$scene" --hardware --profile both --tour --width 864
```

### Gallery views at 1920 × 1080

The [beach comparison](https://happycatkitten.github.io/Schwartz/#upgrades/17) shows the six pinned pages against the settled stream. Each view also has a third, conventional Full capture. The [measurements](sand-hd.json) below compare each side with that reference before any gallery compression. Both streamed renders use WebGPU with CPU page requests and 16 stationary frames after convergence. The two close-ups and the tour frame use the same poses as the 864-pixel test above.

| View | Coarse mean RGB error | Streamed mean RGB error | Pixels changed after streaming vs Full | Peak channel error |
|---|---:|---:|---:|---:|
| Jetty at 21 s | 6.291861 | 0.000017 | 83 | 3 |
| Rowboat | 6.652442 | 0.000055 | 139 | 6 |
| Shore | 1.907690 | 0.000003 | 19 | 1 |
| Bay | 2.214033 | 0.000026 | 143 | 2 |
| Lagoon | 7.302025 | 0.016435 | 36,389 | 134 |

These are whole-frame errors on 0–255 RGB. The lagoon has much larger differences at individual pixels. Multiple rock and cliff meshes change level together. The comparison measures the combined effect of all six meshes, their shadows and the rest of the scene. The 1080p check used `--width 1920 --hardware --save dist/sand-hd` with the same command as above. The saved PNGs encode the raw bytes used for comparison. WebP thumbnails on Pages are for visual review.

For the newer GPU request path, see the [six-scan offscreen test](../../docs/gpu_geometry.md#offscreen-siblings-in-the-six-scan-cove).

## Camera motion

`--motion` tests the four streamed meshes individually with all pages resident. It uses 241 camera poses per run with frustum tests, a 720 px focal length, 1 px target, 512 pages and 120,000 triangles. Each camera sweeps through ±0.24 radians of azimuth while approaching from 16 root radii to one radius and returning. The table sums the four independent meshes at each elevation. Page entries count drawn pages absent from the previous draw list after the opening pose.

| Elevation | Cooker | Far triangles | Mean triangles | Page entries |
| --- | --- | ---: | ---: | ---: |
| 5° | Spatial | 69,172 | 207,297 | 232 |
| 5° | Graph | 40,456 | 191,081 | 220 |
| 75° | Spatial | 69,172 | 206,740 | 233 |
| 75° | Graph | 40,456 | 190,026 | 220 |

Retaining the previous cut across frames trades a little more geometry for stability. To isolate threshold behavior, a second replay alternates projected root error between 1.04 and 0.96 px. Every mesh at both elevations toggles 40 times with a fresh cut and zero times with the existing 15% hysteresis band. The smooth approach still changes pages as detail becomes visible. No direction-specific quality multiplier was applied.

## Hosted scene

Cook the SDK with `--graph` and package the hosted scene with `--geometry` as in the [Cove recipe](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove). Run the [Playwright check](../../tests/showcase/README.md#cove-geometry) on that generated site.

```sh
node tests/showcase/cove_geometry.mjs --hardware --site dist/site/scenes/smugglers-cove
```

The [spatial run](../Geometry/cove.json) uses 2.5 px Compact and 1.25 px Full. The [graph run](cove.json) spends some of the savings on a finer 2 px Compact and 1 px Full target. Both used the same SDK, textures and placements on WebGL 2 with AMD integrated graphics through ANGLE Vulkan. The test stops one second into each shot, waits for pages and counts all binary response bodies with HTTP caching disabled. HTML and HTTP headers are excluded. Image error is mean absolute RGB difference from the corresponding conventional profile across the entire 960 × 450 frame at the fort, nine seconds into the tour.

| Profile | Opening bytes | Eight-view bytes | Fort RGB error / 255 |
| --- | ---: | ---: | ---: |
| Compact conventional | 60,849,470 | 60,849,470 | Reference |
| Compact spatial | 62,048,497 | 70,126,657 | 2.1710 |
| Compact graph | 61,239,946 | 68,329,943 | 2.1708 |
| Full conventional | 146,144,675 | 146,144,675 | Reference |
| Full spatial | 141,082,568 | 153,684,736 | 0.3090 |
| Full graph | 140,274,017 | 151,167,028 | 0.2598 |

The four compressed startup chunks fell from 1,199,027 to 390,476 bytes. All optional page bodies fell from 14,743,367 to 12,013,071 bytes. There were no repeated GETs on either eight-shot route. Full streaming opened with fewer bytes than conventional delivery, then exceeded it after the tour visited the whole island. Ordinary Compact omits the high-detail meshes altogether, so the two Compact comparisons measure a change in content as well as a change in delivery. The runs also test page pressure and damaged root and refinement responses. They do not establish a frame-time advantage.

## Lossless page compression

Start with the unmodified graph archives in a Cove workspace. The [benchmark](page_codec/run.py) writes candidates in a temporary directory, verifies every decoded page in native Rust and WebAssembly, and records the [results](page_codec/results.json). It requires Python 3.11+, Cargo with the `wasm32-unknown-unknown` target, and Node.js. The four input hashes are in the results file.

```sh
python benchmarks/Hierarchy/page_codec/run.py "$cove/cooked/geometry" --out dist/codec.json
```

For a release, add `--page-codec` alongside `--graph` when running the [Cove SDK stage](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove). This changes the archives in that workspace. Keep `--geometry` for packaging as usual. The [page decoder](../../docs/clusters.md#lossless-page-compression) supports both encodings.

| Scan | Pages | Legacy root | New root | Legacy all | New all |
| --- | ---: | ---: | ---: | ---: | ---: |
| Cliff 05 | 45 | 83,258 | 53,518 | 2,752,240 | 1,854,462 |
| Cliff 02 d | 31 | 96,791 | 61,817 | 2,514,658 | 1,659,209 |
| Cliff 04 | 31 | 101,953 | 65,014 | 2,471,019 | 1,636,563 |
| Rocks 03 | 63 | 108,474 | 67,837 | 4,275,154 | 2,848,695 |
| Total | 170 | 390,476 | 248,186 | 12,013,071 | 7,998,929 |

These are response body bytes using the site's gzip level 7. The first request includes the header, directory and root page. Each refinement is compressed separately. The four opening requests shrink by 36.4% and all 170 requests together shrink by 33.4%. This measures the geometry alone. Actual tours load a subset of pages and also fetch the SDK, scene, textures and lighting. Uncompressed archive size falls from 13,022,999 to 10,089,777 bytes. Both decode to 23,561,628 bytes of vertex and index data across all levels.

The [probe](page_codec/probe.rs) compares each node's bounds, links, error and counts as well as every index and all 12 float fields, including signed zeros. It then decodes all 170 pages on one thread. The median of 11 passes after three warmups was 36.38 ms with legacy pages and 32.56 ms with byte planes on x86-64. [Node WebAssembly](page_codec/wasm.mjs) took 47.54 and 37.09 ms respectively. The two formats alternate running first. Timings include page checksums, validation, allocation and disposal. They exclude directory parsing, gzip, I/O, GPU uploads and drawing.

## GPU page requests

Cook Cove with `--graph --webgpu` and package with `--geometry`. The [browser test](../../tests/showcase/cove_demand.mjs) compares the standard CPU planner, GPU feedback and [GPU traversal](../../docs/gpu_geometry.md#gpu-traversal-of-the-full-hierarchy). All three keep the same WebGPU renderer, current-frame depth, mesh archives and profile budgets.

```sh
node tests/showcase/cove_demand.mjs --hardware --tour --profile both \
    --site dist/site/scenes/smugglers-cove --out dist/cove-demand.json
```

Omit `--tour --profile both` for a single-view Compact smoke test. Use `--width` to change the render width. The test also switches the requester, page renderer, temporal AA and coarse coverage at a fixed clock, and checks that WebGL 2 uses CPU requests.

The [recorded run](demand.json) used AMD RDNA 2 at 900 × 506. Each row starts with a fresh browser context. The same cache then visits 5, 9, 13, 17, 21, 1, 25 and 29 seconds. A loopback server counts every compressed mesh response body, including four roots totaling 390,476 bytes. It excludes unrelated assets and HTTP headers. GPU readback counts proposal bytes copied during convergence. Dedicated diagnostic reads and the subsequent 16 still frames are excluded. The renderer resets the same temporal phase before comparing images.

| Profile | Page requests | Mesh GETs | Mesh bytes | GPU readback bytes | Frames to settle first shot |
| --- | --- | ---: | ---: | ---: | ---: |
| Compact | Standard | 118 | 8,275,852 | 0 | 12 |
| Compact | Feedback | 106 | 7,494,524 | 764 | 14 |
| Compact | Traversal | 106 | 7,494,524 | 17,936 | 8 |
| Full | Standard | 165 | 11,667,046 | 0 | 10 |
| Full | Feedback | 161 | 11,419,857 | 928 | 14 |
| Full | Traversal | 162 | 11,505,206 | 28,728 | 9 |

Both GPU modes reduced Compact mesh transfers by 9.4%. In Full, feedback transferred the least geometry. Traversal can request descendants before their parents arrive, at the cost of a larger GPU readback. The largest mean absolute RGB change from the standard planner was 0.01134 on a 0–255 scale across all settled frames. Network and callback timing affect convergence counts. These results do not establish an FPS advantage.

## Combined delivery results

The [four-scan run](packed-demand.json) repeated that same eight-view test with the lossless page encoding. The [live Cove](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/2/5/traversal) now includes two additional [sand scans](#dense-seams-in-sand). The table counts only the four original meshes. Both runs made the same number of requests in each corresponding row.

| Profile | Selection | Prior bytes | New bytes | New requests | GPU readback bytes |
| --- | --- | ---: | ---: | ---: | ---: |
| Compact | Standard | 8,275,852 | 5,499,717 | 118 | 0 |
| Compact | Feedback | 7,494,524 | 4,978,114 | 106 | 780 |
| Compact | Traversal | 7,494,524 | 4,978,114 | 106 | 17,080 |
| Full | Standard | 11,667,046 | 7,764,586 | 165 | 0 |
| Full | Feedback | 11,419,857 | 7,599,205 | 161 | 904 |
| Full | Traversal | 11,505,206 | 7,656,116 | 162 | 25,832 |

On Compact, changing the encoding alone saved 33.5% with Standard selection. Adding GPU traversal saved another 9.5% of the smaller total, for a combined 39.8% reduction. The worst mean pixel difference between request methods was 0.01134 on a 0–255 scale. The decoder tests cover exact geometry. Selecting different cuts can still change a pixel.

The [separate delivery test](packed.json) at 960 × 450 counts **all scene bytes**, including the player. A conventional Full load took 146,161,450 bytes. Streaming opened at 140,148,502 and reached 147,411,366 after eight views. The streamed version still transferred slightly more over a whole tour. Compact opened at 60,866,245 bytes conventionally and 61,114,431 with the four streamed roots. After eight views it reached 65,836,051 with high-detail geometry omitted from the conventional Compact scene. No mesh was requested twice.
