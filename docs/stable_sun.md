# Stable sun shadows

Enable `stable_sun` when a camera needs to resolve small cast shadows across both directional cascades. It includes [shadow_pages](shadow_pages.md). For WebGPU, also add `shadow_feedback` and enable it on the engine. WebGL 2 uses the camera predictor alone.

```toml
[engine]
modules = ["stable_sun", "shadow_feedback"]
```

```js
engine.quality = 2
engine.setShadowFeedback(true) // Only available with the shadow_feedback module
engine.setStableSun(true)      // On by default in a stable_sun build
engine.draw(0)
console.log(engine.lightingStats().shadowPages, engine.sunPageStats())
```

Use `setStableSun(false)` for the older one-level planner. Changing modes clears mappings. `setShadowPages(false)` switches off both planners and keeps the ordinary cascades. A Rust game using the renderer gets the same default as the browser. A standalone `ShadowPages::default()` starts with one level until `set_stable_sun(true)`.

## How the atlas works

- The near window contains 12 × 12 cells, each 3 m across. The outer window contains 10 × 10 cells, each 6 m across. Both snap to light-space world coordinates and follow the view, focused 10 m and 39 m ahead. Receivers within 28 m use the near window where available. Other receivers use the outer window. Missing data falls back to the existing cascades. Four depth comparisons use the receiver plane to avoid moving a thin shadow sideways at grazing angles.
- These 244 virtual addresses share the original 64 physical slots, four-texel guard bands, 1,104-byte uniform table and optional 512-word feedback histogram. The last table row carries a signed translation, scale and layout marker. It receives no votes. At quality 2, both planners may request 44 pages and draw three per frame into one 2048 × 2048 atlas. The streaming budget can reduce those limits.
- A narrow lens concentrates near votes in a small region. The predictor compensates with the projected area of each depth slice. Receiver measurements from WebGPU move with each window independently. The planner reduces the influence of empty-space guesses when fresh evidence covers much of the screen and rejects old packets after cuts. Requested pages gain priority for two ticks. Unrequested pages keep their blend for five ticks before fading and can be evicted to satisfy new requests.
- A changed fixed caster invalidates pages touched by its previous and current world bounds, including the guard band. Custom mesh replacements, more than 128 dirty bounds, changes to the projection key or explicit renderer invalidation can still flush the atlas. Dynamic actors use the existing moving-shadow pass.
- A small solar rotation can retain the previous virtual projection. Its cumulative directional error is compared with half a near texel over a representative 45 m path, scaled by the absolute vertical sun component clamped to 0.18–1. The direct light and ordinary cascades follow the exact direction. Larger changes rebuild pages. Rapid day cycles can still spend much of their time on cascade fallback.

`sunPageStats()` reports requested `near` and `far` cells, the current `missing` count after drawing, warm `retained` slots outside demand, and `invalidated` slots from local edits. `heldSun` and `sunErrorRadians` describe projection reuse. Receiver misses count sampled surfaces lacking pages inside the relevant windows. A zero receiver count says nothing about coverage outside those windows.

## Repeat the South Arcade comparison

The [level generator](../examples/sundial/arcade.rs) creates a plaster wall at z = 0, railings, trees, a bronze medallion and a tiled street. The [browser test](../tests/stable_sun.mjs) compares the old and new planners in one SDK. Quality, geometry, sun, camera and the fixed simulation clock match. TAA is off. It waits for the previous receiver packet to remove readback latency as a variable. This is a quality test and does not measure real-time throughput.

Run from the repository root with Rust, the WebAssembly target, Python 3, Node, Playwright and a recent Chromium supporting `Float16Array`. Set `CHROME_BIN` to an installed Chromium executable if needed. The capture directories must be new.

```sh
cargo test --lib --features stable_sun,shadow_feedback,stream_budget
cargo test --example sundial --features levels
mkdir -p dist
cargo run --release --example sundial --features levels -- dist/arcade.scw --arcade
python3 build.py --compact --modules stable_sun,shadow_feedback,finishes,indirect,skies,levels \
    --sdk-only --sdk dist/arcade.mjs --level dist/arcade.scw
node tests/stable_sun.mjs --hardware --sdk dist/arcade.mjs --out dist/sun-hd --width 1280
node tests/stable_sun.mjs --hardware --sdk dist/arcade.mjs --out dist/sun-960 --width 960
node tests/stable_sun.mjs --hardware --sdk dist/arcade.mjs --out dist/sun-gl --width 640 --gl
python3 benchmarks/Shadows/stable_results.py dist/sun-hd dist/sun-960 dist/sun-gl \
    --out dist/sun-measurements.json
```

The [verifier](../benchmarks/Shadows/stable_results.py) checks matching poses, actual lenses, paired PNG dimensions and digests, every frame's budget, coverage, recovery, shadow motion and changes at both medallion positions. WebGL 2 runs a static comparison and counter checks only. The WebGPU measurements come directly from the floating-point visibility and coverage buffers. The display PNGs accompany those readings.

## Measured hardware results

The [recorded trials](../benchmarks/Shadows/stable-sun.json) used an AMD integrated RDNA 2 GPU. Each WebGPU configuration produced 191 frames and ten PNGs at each resolution. Each WebGL 2 configuration produced 150 frames and ten PNGs. The table shows the 1280 × 720 WebGPU pair. Each arrow goes from the single level to the two levels.

| View | Rail contrast | Draws over 28 ticks | Ticks to satisfy demand | Ticks to zero in-window receiver misses |
| --- | ---: | ---: | ---: | ---: |
| 8 m, 17° sun | 0.180 → 0.594 | 44 → 29 | 15 → 10 | 4 → 4 |
| Cut to 60 m | −0.018 → 0.339 | 44 → 44 | 15 → 15 | 5 → 10 |
| Return to 8 m | 0.180 → 0.594 | 27 → 12 | 9 → 4 | 4 → 4 |
| 7° sun | 0.240 → 0.738 | 44 → 29 | 15 → 10 | 4 → 4 |
| Slide medallion 1.53 m | 0.240 → 0.738 | 44 → 1 | 15 → 1 | 4 → 1 |

A tick is one draw call to the engine. Recovery is the first tick with zero misses through the rest of the 28-tick settle. Demand includes the protective halo surrounding observed cells. At 60 m the new planner took five more ticks to cover its larger receiver set. In that view the histogram grew from 15,687 to 100,570 samples, including 96,286 outer-level samples. The fraction of the common wall rectangle without a mapped page fell from 100% to 0%. Average fine-shadow blend across the new receiver set was 0.954. On WebGL 2, prediction alone took one extra tick to settle the far view and return cut.

- **Detail.** Rail contrast subtracts mean visibility at projected bar centres from visibility in the intervening gaps. A negative result indicates a misplaced or unresolved shadow. Mean absolute differences between adjacent pixels in the branch patch rose from 0.0221 to 0.0596 at 60 m and changed from 0.0398 to 0.0388 at 8 m. This measures edge strength and can include aliasing.
- **Travel.** Across 16 one-pixel camera steps, mean absolute visibility change after reprojection on the wall fell from 0.000423 to 0.000274.
- **Sun.** Twenty azimuth steps of 0.00005° produced mean frame-to-frame visibility change of 0.00637 before and 0 after. The atlas drew 60 pages before and 0 after. Peak difference between lighting and the retained projection was 0.00001664 rad. The test also jumps from 17° to 7° elevation to force a rebuild.
- **Caster.** The first frame after the edit measured visibility of 0.974 at the vacated position and 0.007 under the moved hub. One page was invalidated. Both views settled at 1 and 0 respectively.

These results describe a single directional light, a controlled camera path and a particular GPU. The two levels can change sharpness at their boundary. Depth precision, projected receiver coverage, crowds of moving casters and feedback latency still affect other scenes.
