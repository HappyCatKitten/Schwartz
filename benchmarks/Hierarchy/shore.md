# Shoreline geometry comparison

The [measurement file](shore.json) compares the original six-scan Full
streamer with the corrected streamer. The reference uses the same scene,
materials and camera with the complete conventional near tier available.
These are differences within Schwartz. They do not measure Unreal parity.

## Why the lagoon changed

Two placements each of Cliff 05 and Rocks 03 can share the same physical
mesh buffers. The GPU planner charged each placement for a separate copy of
every possible page. The visible models and all six pinned roots consequently
appeared to need 44,423,244 bytes. The archive directories give 30,933,096
bytes of unique buffers, inside the 41,943,040-byte limit. The repair counts
shared detail storage once. Each placement still reserves its own dispatch
records and triangle allowance. These figures describe the planner's full
hierarchy estimate. Fewer pages are resident in the measured view.

With eight samples, increasing only the byte limit eliminated nine budget
denials. Raising the triangle cap alone or requesting zero pixel error left
all nine. The old policy had 49 unmatched opaque depth edges both with
directional shadows and with direct sun visibility forced to one on the
reference and streamed paths. Streaming only the sand against resident
cliffs left zero unmatched edges. Streaming only the cliffs left 11.
Changing which scans compete for storage also changes which cuts fit.
The single-model comparisons therefore do not add up to the combined error.

The ten-step approach isolates a level change. At steps nine and ten the
original GPU selection switched from page 11 to its parent 5 and immediately
back for one Cliff 05 placement. The byte-accounting fix removed that switch
without changing the original one-pixel target. The optional Full setting of
0.5 pixels reduced the residual further on both Lagoon and Bay. The six-scan
profile uses this setting by default. Compact keeps its two-pixel target.

## Results

The AMD RDNA 2 WebGPU run used Full at 864 × 486, a fixed clock, the CPU
page requester and GPU selection. Each 12-step track moves 5.1 m to the
right and 7.5 m forward relative to its starting heading. Each cell gives
the original result followed by the corrected result.

| View | Still mean RGB | Maximum channel error | Changed pixels | Unmatched edges | Maximum edge displacement (px) | Peak temporal residual change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Lagoon | 0.0148137 → 0.0001135 | 70 → 13 | 6,779 → 64 | 44 → 0 | 1 → 0 | 135 → 13 |
| Rowboat | 0.0000151 → 0.0000151 | 2 → 2 | 12 → 12 | 0 → 0 | 0 → 0 | 7 → 7 |
| Surf | 0.0000198 → 0.0000198 | 2 → 2 | 16 → 16 | 0 → 0 | 0 → 0 | 2 → 2 |
| Bay | 0.0065039 → 0.0000230 | 42 → 1 | 1,351 → 26 | 23 → 0 | 3 → 0 | 87 → 3 |
| Tour at 21 s | 0.0000262 → 0.0000262 | 3 → 3 | 19 → 19 | 0 → 0 | 0 → 0 | 6 → 6 |

The Lagoon still selected 332,731 → 390,239 streamed triangles.
Geometry transfers rose from 6,794,422 to 8,166,613 bytes at that view.
The number of pixels above 12 dropped from 24 to 1.
Mean temporal residual change fell from 0.0223555 to 0.0001862.

## What the measurements mean

* Each still starts after request convergence, a history reset and 16 draws
  with the simulation time held fixed. All five views reuse the cameras from
  [the sand test](../../tests/showcase/cove_views.mjs). Only the camera moves
  during the motion sequence. A separate warm-up traverses the path before
  each measured run to isolate changing cuts from asynchronous network stalls.
* The runner reads the WebGPU surface directly. RGB error is absolute channel
  difference on a 0–255 scale. Mean covers all channels of the entire frame.
  A changed pixel has any nonzero channel difference. The `over12` count uses
  a strict threshold on the largest channel difference per pixel. In the
  change maps, dark pixels match, blue indicates 1–12, and orange or red
  indicates a difference above 12.
* An independent readback examines the primary opaque depth attachment.
  A foreground pixel marks an edge if any four-connected neighbour has a
  value of `1 - depth` more than 5% smaller. This includes internal occlusion
  boundaries. It excludes transparent water and colour or shadow edges.
  The silhouette map shows matching edges in grey, reference-only in red
  and candidate-only in cyan. Displacement is the nearest Euclidean distance
  to an edge in the other mask, measured in both directions. The mean and
  95th percentile include all exact matches at distance zero.
* Temporal residual change measures the absolute change from the previous
  frame in the **signed** streamed-minus-reference RGB difference at each
  screen pixel. Common motion cancels. Channels can differ by up to 510.
  This is a diagnostic for popping, also sensitive to disocclusion and
  temporal filtering. It cannot attribute an isolated change to LOD alone.
  The verifier checks actual selected page IDs against the archive parents
  and records ancestor replacements separately from simple visibility changes.
* `fetched` counts cumulative compressed geometry bodies, including roots.
  Texture and application downloads are excluded. This test makes no frame
  rate claim. Reference and streamed images can share the same content flaws.

## Reproduce

Build the six-scan [Cove site](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove)
with `--sand --webgpu` and package with `--geometry`. Use the same on-disk
site for all comparisons. Run a current Node.js with Playwright and a
WebGPU-capable browser. The runner accepts `CHROME_BIN` and
`SCHWARTZ_PLAYWRIGHT` for installations outside the repository.

To reproduce the release modules, set `before` to a checkout of `894f527`,
`after` to a checkout with the quota change, and `cove` to the cooked
workspace's parent directory. Install the Rust WebAssembly target first.
The two builds must use the same SDK features and shader interface.

```sh
results="$(mktemp -d)"
scene=dist/site/scenes/smugglers-cove
features="$(python3 -c 'import json,sys; print(",".join(json.load(open(sys.argv[1]))["modules"]))' "$cove/cooked/build.json")"
compile_shore_module() {
    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="${CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS:-} -Ctarget-feature=+simd128" \
      cargo rustc --manifest-path "$1/Cargo.toml" --lib --release --no-default-features \
        --features "$features" --target wasm32-unknown-unknown --target-dir "$results/build" --crate-type cdylib
    cp "$results/build/wasm32-unknown-unknown/release/schwartz.wasm" "$results/$2.wasm"
}
compile_shore_module "$before" control
compile_shore_module "$after" fixed
node --test tests/showcase/shore_metrics.test.mjs
cargo test --lib --no-default-features --features geometry_traversal,instancing
capture_shore() {
    node tests/showcase/cove_shore.mjs --site "$scene" --hardware --width 864 \
      --control "$results/control.wasm" --control-target 1 "$@"
}
capture_shore --diagnose --samples 8 \
  --cases resident,baseline,large,maximum,noSunRef,noSun,cliffs,sand --out "$results/pilot.json"
capture_shore --diagnose --samples 8 \
  --cases resident,baseline,bytes,triangles,zero,cpu,slot9,slot12,slot24 --out "$results/isolate.json"
capture_shore --wasm "$results/fixed.wasm" --samples 16 --steps 10 --travel 6 --target 1 \
  --views lagoon,bay --cases resident,baseline,fixed,half --out "$results/focus.json"
capture_shore --wasm "$results/fixed.wasm" --samples 16 --steps 12 --travel 6 \
  --target 0.5 --out "$results/route.json" --save "$results/frames"
node benchmarks/Hierarchy/shore.mjs --site "$scene" --route "$results/route.json" \
  --pilot "$results/pilot.json" --isolate "$results/isolate.json" \
  --focus "$results/focus.json" --strict --out "$results/summary.json"
```

The control and candidate modules are injected only into the local test
server's responses. The site stays untouched. The two diagnostic captures
can also use the historical six-scan site directly by omitting `--control`.
The original eight-sample probes used that hosted module. The paired
16-sample comparisons use matching release builds. The `--save` directory
contains the original readbacks, change maps and silhouette maps for each
pose, plus the worst motion interval per arm. For a time-matched comparison
use `lagoon-baseline-motion.png` and `lagoon-fixed-matched.png`.
