# Lightwalk

[Frame evidence](volume-results.json) · [Recovery summary](volume-summary.json) · [Rust implementation](../../src/radiance/volume.rs) · [Scene](../../examples/lightwalk.rs)

Two camera-relative light fields follow the player through a pair of emissive galleries. The camera travels 72 m past the entrance, turns, returns and jumps to a second floor at `[1024, 33.78, 128]`. On one AMD integrated GPU the original view returned **pixel for pixel** on WebGPU and WebGL 2 after both trips. Recolouring the side light and restoring it also recovered the same final-lit image.

## What changed

Add the optional `radiance_stream` module and enable it after loading the scene. The module brings in the existing `radiance` solver. One-level mode remains the default.

```js
engine.configureRadianceStream({spacing: 0.5, surfacesPerFrame: 2048});
engine.setRadiance(true);
engine.draw(0);
const {near, far} = engine.radianceStreamStats();
console.table([near, far]);
```

The Rust entry points are `Field::configure_stream(spacing, maps, limit)` and `Field::region_stats()`. Near spacing accepts 0.125 to 1 metre and the total light-source budget accepts 32 to 16,384 surface cells per draw. Use the same optional `maps` bytes as [ordinary radiance](../../docs/radiance.md). Existing `configureRadiance()` selects a single following or authored volume and clears the table unless supplied again. `radianceStreamStats()` returns null in single-field mode. `setRadiance(false)` pauses either mode and preserves its configuration.

| At default settings | Near | Far |
| --- | ---: | ---: |
| Surface pitch | 0.5 m | 2 m |
| Grid span | 24 × 12 × 24 m | 96 × 48 × 96 m |
| Origin step | 2 m | 8 m |
| Maximum surface evaluations per draw | 1,366 | 682 |
| Probe spacing | 1 m | 4 m |

Each region voxelizes the current scene and nearby resident actors on a lattice crossing or a geometry edit. It maps overlapping surface cells by world position, normal, material and shadow flags. A shifted lattice or changed blocker can affect distant shadows, so the queue conservatively revisits existing sources too. The solver prioritizes newly exposed and in-frustum cells. Waiting cells gain priority every tick to prevent starvation. The visibility estimate uses cell centres in the camera frustum and does not resolve occlusion.

A material edit relights just the changed cells. A changed finite light visits cells in either its old or new sphere. An animation outside both grids cannot force a new lighting solve. Each region retains probe links where their intersections remain valid. A large jump replaces the old atlas content and builds visibility from scratch. Newly uncovered cells begin with their own emission. Under the shared stream policy a deferred draw keeps the old transforms paired with the previous atlas.

The two grids share texture slot 26. The extra row stores their relative origin in fine cells and two occupancy flags, so no additional texture or uniform binding is necessary. `stream_budget` reserves 775,296 bytes on each side for the 288 × 673 RGBA8 atlas whenever this module is compiled. This leaves room to switch at runtime. That number excludes CPU grid and transport workspace. [Layout tests](../../tests/frame_layout.rs) measured 2,768 frame-uniform bytes for this SDK and exactly 16,384 with every Cargo feature enabled in Rust, GLSL and WGSL.

A smooth edge weight blends coarse irradiance into the fine grid. The fine field keeps its own wall rejection in the interior, and only the fine grid feeds local glossy rays. The material-aware SCCARDS2 capture, when included, remains a separate authored layer. Streaming operates on the Rust voxel field and the currently available scene geometry. It cannot infer missing buildings outside the resident world.

## Measured recovery

Brave 155.0.8059.40 used WebGPU and WebGL 2 via ANGLE on the same AMD RDNA 2 adapter. The timing runs used 960 × 540, quality 2, no temporal AA and no separate stochastic screen-space indirect pass. Each route ran serially. The browser captured the actual presented image after the queue settled.

**Walking.** A second route walks from z = −22 m to −38 m and back across the former −30 m boundary. The simulated pace is 1.5 m/s sampled at 24 draws/s, or 0.0625 m per draw. This is a fixed camera path with no display pacing. Over 512 moving draws the near field scrolled 16 times and had unfinished work on 112 draws. The far field scrolled four times with 16 draws carrying unfinished work. All scrolls recovered within eight and five draws respectively, before the next scroll of the same layer. Both APIs gave matching queue counts. The return frame matched the approach exactly.

**Fast crossing.** Three fresh launches each took 190 measured draws per backend. The stress path deliberately moves one metre per draw. Near work remained pending on 142 of the 143 intermediate moving samples and far work on 72. At the end of that traversal the renderer needed seven draws including the arrival frame. A stale region still has queued surface evaluations or pending probe slices. This metric is conservative and does not mean every pixel in the region is wrong.

| Station | Draws to settle | WebGPU median ms | Worst ms | WebGL 2 median ms | Worst ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Entrance | 8 | 76.9 | 78.5 | 70.2 | 98.1 |
| 72 m out | 7 | 51.2 | 55.3 | 45.5 | 46.6 |
| Turn around | 1 | 5.4 | 5.5 | 4.9 | 5.0 |
| Return | 7 | 53.0 | 55.3 | 44.6 | 45.6 |
| Teleport | 8 | 68.9 | 74.6 | 62.4 | 63.7 |
| Teleport back | 8 | 72.1 | 77.7 | 66.6 | 67.6 |
| Change a lamp | 4 | 37.6 | 65.1 | 35.1 | 38.9 |
| Restore lamp | 4 | 38.3 | 39.4 | 35.7 | 36.6 |

Each station sums draw-to-completion elapsed times through the first quiet draw. Columns report the median and maximum sum across the three launches. WebGPU waits for submitted work. WebGL forces a synchronous one-pixel read because browser drivers can return early from `finish()`. These measurements include CPU work, browser scheduling and synchronization. They exclude capture encoding and display refresh. Raw submit timings cover only the synchronous draw call. Timing samples are stored as integer microseconds even where the browser clock has coarser resolution.

At the entrance the first 1,366 fine evaluations all targeted in-frustum cells. Changing one cove's emission relit 160 of 6,093 fine cells and 12 of 810 coarse cells. No new probe visibility rays were traced. The budget limits two-sided source shading, while geometry rasterization, cold visibility and final gathers can still spike. A cold teleported field cannot reuse the previous room's rays.

## Reading the pictures

The three 1920 × 1080 frames use the same pose, exposure, reflection phase and 32 temporal draws each. The anchored control has a 60 × 30 × 60 m region centred at `[0, 2, 0]` and the fine control follows the camera at 0.5 m spacing. Compare `webgpu-anchored.png`, `webgpu-fine.png` and `webgpu-beyond.png` under the gallery output. Look at the coloured sides of the matte sphere and the far plinths. Each emitter has only a 5 cm direct light radius. The remote matte orb still has a broad pink patch from the coarse grid, and the polished orb shows stepped reflections. Fine off-screen geometry can be lost at these voxel pitches.

The two-level image changed mean RGB by 11.42 code values out of 255 versus the anchor and 2.64 against fine-only. These numbers measure response to the extra world-space lighting. They provide no reference-renderer accuracy claim. Across paired 960 × 540 captures the largest cross-API mean error was 0.0151 code values rounded up. At most 0.031% of pixels differed by more than 16 in any channel. A few isolated pixels differed by as much as 247.

## Reproduce

Use the repository's Rust, Wasm, Node and Python build environment and a hardware WebGPU browser with Playwright. Set `SCHWARTZ_PLAYWRIGHT` and `CHROME_BIN` if needed. Run from the repository root with fresh output directories.

```bash
set -eu
out=$(mktemp -d)
cargo test --release --no-default-features --features radiance_stream,stream_budget,levels,partition \
  --test radiance --test radiance_stream --test frame_layout
cargo test --release --all-features --test frame_layout
cargo run --release --no-default-features --features levels --example lightwalk -- "$out/lightwalk.scw"
python3 build.py --compact --modules radiance_stream,webgpu,bloom,taa,reflections \
  --level "$out/lightwalk.scw" --sdk "$out/atlas.mjs" --sdk-only
run=(node benchmarks/Lighting/volume.mjs --sdk "$out/atlas.mjs")
"${run[@]}" --cpu --out "$out/preflight"
for i in 1 2 3; do
  "${run[@]}" --hardware --out "$out/run-$i"
done
"${run[@]}" --hardware --walk --out "$out/walk"
"${run[@]}" --hardware --gallery --backend webgpu --out "$out/gallery"
python3 benchmarks/Lighting/volume_results.py "$out"/run-{1,2,3} \
  --walk "$out/walk" --gallery "$out/gallery" --out "$out/report"
```

The CPU preflight runs Wasm with inert GPU imports. The Rust tests compare complete settled atlases against independent cold single-field solves at both pitches. The collector checks 63 raw image files, verifies hashes and requires matching camera paths, counters and recovery across paired runs. In the archived JSON each entry in `path` gives the station, pose, draw count and first settled draw or null. Each draw stores near and far values in `columns` order, with timing pairs of submission and synchronized elapsed microseconds per launch. Run `python3 benchmarks/Lighting/volume_results.py` without arguments to regenerate and check the published summary. Hardware and later builds can change the timings and hashes.
