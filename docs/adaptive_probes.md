# Adaptive diffuse probes

[Compare both grids](https://happycatkitten.github.io/Schwartz/#upgrades/15) · [Run the experiment](https://happycatkitten.github.io/Schwartz/#demo/lightwell/100/rails/adaptive)

A regular grid can miss an entire narrow receiver. In this Lightwell scene the twenty rails have the same finish. No direct lamp reaches them. Ten fall between probe centres and lose the light from the emitters behind the camera. The adaptive pass finds the missing receivers and traces their illumination.

| Regular grid | Adaptive probes |
| --- | --- |
| ![Ten dark strips alternating with lit rails](media/regular-probes.webp) | ![All twenty rails receiving off-camera light](media/adaptive-probes.webp) |

## Use it

In Lightwell, select **Rails**. **Regular** and **Adaptive** use 640 × 360 pixels on every display so the grid cannot move when you resize the window. **3× reference** traces the same view at 1920 × 1080 with the regular grid. **Tilt** moves the receivers close to the back wall and turns them 48°. Both the player and the error test build the rails from the same [geometry](../examples/card-room/rails.mjs).

Build with `--modules adaptive_probes` for WebGL 2 or add `webgpu` for both backends. The feature includes `surface_cache`. Native builds use the GLSL path. Install a [surface capture](card_cook.md), use positive diffuse and bounce strengths and select quality 1 or higher.

```js
engine.setSurfaceCache(cards)
engine.setAdaptiveProbes(true)       // Up to 32,768 extra probes
engine.draw(0)
console.log(engine.lightingStats().adaptiveProbes)
engine.setAdaptiveProbes(true, 8192) // Limit work on constrained hardware
engine.setAdaptiveProbes(false)      // Restore the original grid
```

The feature starts disabled. The optional limit accepts integers from 1 to 262,144. The Rust API takes the limit directly with `engine.set_adaptive_probes(8192)?` and uses zero to disable. A setting change invalidates screen-probe history and preserves the lit world capture. Use `engine.configureSurfaceCache({view: 1})` to see the regular field with accepted extra positions in yellow. Switch back to view 0 to see the reconstructed result.

## Selection and history

One ordinary probe remains at each tile centre. For every eligible tile, two interleaved sweeps inspect each pixel row and column twice. A depth and normal test ranks uncovered surfaces, with a preference for a nearer foreground face. The four existing neighbours can veto an extra trace if they already cover the chosen surface. Unused slots skip ray tracing. The same [card tracer](card_gpu.md), optional emitter proposals and sample counts apply to both kinds of probe.

The half-resolution gather fades in extra donors where regular support is weak. It tests both tangent planes and checks a midpoint to reduce interpolation across intervening geometry. Moving surfaces can transition between regular and extra history. Reprojection rejects inconsistent positions, normals and eye depths. A single extra location cannot represent every surface in a densely layered tile.

The raw target t55 keeps its ordinary left columns. Extra columns hold radiance and a nonzero local pixel address. The two filtered histories t56 and t57 store both probe sets plus a third region for the selected address, extra normal and a coarse normal for the corresponding regular probe. Their left regions retain the standard encoding. This adds one optional 16-byte frame field, no texture bindings and no draw calls. A limited budget distributes eligible tiles across rows. The compact layout reserves a whole final column even for a partial quota.

After a draw, `capacity` and `rayLimit` bound extra work for that frame. `extraBytes` counts added RGBA16F texels across the three targets. With 36 rows and a 701-probe limit the additional storage is 28,800 bytes. The runtime never reads probes back to the CPU. The tests count actual traces from nonzero raw addresses.

## Measurements

The AMD RDNA 2 test used 640 × 360, quality 2, no TAA and 24 stationary frames. It measured linear HDR luminance in the middle two columns of each rail. The reference ran the original tracer at 1920 × 1080 with the same camera and geometry. A ten-frame pan moved the camera by one projected rail pixel per frame, sampling the same physical receiver each time. This reference measures undersampling relative to a denser grid. It does not establish physical accuracy.

| Lightwell mean absolute error | Regular | Adaptive |
| --- | ---: | ---: |
| Stationary rails | 0.07863 | 0.00241 |
| Tracked rails during the pan | 0.08220 | 0.00507 |
| Slats tilted 48° close to the back wall | 0.01298 | 0.00150 |

WebGPU traced 1,481 extras and WebGL 2 traced 1,479 out of 2,304 eligible positions. Both recovered all ten missing rails. Closing the shutter behind the camera left zero measured rail luminance on the first frame and eight frames later. The extra textures occupied 90 KiB. These numbers come from a deliberately difficult alignment of thin geometry.

The next table shows the median of three 64-frame timing runs at the end of the pan. The engine's GPU timers covered the complete frame. WebGL 2 typically delivered 63 results per run because of query latency. Each backend was measured against its own baseline.

| GPU time in ms | Regular median | Adaptive median | Regular p95 | Adaptive p95 |
| --- | ---: | ---: | ---: | ---: |
| WebGPU | 1.188 | 1.354 | 1.243 | 1.405 |
| WebGL 2 | 2.135 | 2.203 | 2.943 | 3.036 |

### Lower Sector

A second hardware test used imported geometry, two diffuse transfer steps, the render graph and diffuse diagnostic mode 4 on WebGPU. It compared 576 × 324 to the regular tracer at three times each dimension after 24 frames at each pose. The script averages the higher resolution radiance in 3 × 3 blocks before compressing each RGB channel with `x / (0.18 + x)`. Edge samples have a reference difference above 0.03 to the right or below.

| View | Extra traces | Mean absolute error | Edge error | Missing lit channels | Bright outliers |
| --- | ---: | ---: | ---: | ---: | ---: |
| Street | 1,153 | 0.02263 → 0.02138 | 0.06359 → 0.05758 | 8,556 → 3,178 | 1,262 → 1,637 |
| Bridge | 1,212 | 0.02168 → 0.02050 | 0.06970 → 0.06510 | 3,043 → 931 | 324 → 393 |

The aggregate error fell by about 5% in both views. More light reached some areas that stayed dark in the reference. The last two columns count individual RGB channels among 559,872. A missing channel is below 0.001 when the reference exceeds 0.01. A bright outlier uses the reverse test.

## Repeat the checks

Use Chromium, Playwright, Python, Cargo and the Wasm target. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` to override their discovery. The first command builds the scene, cooks both captures and produces matched PNG and WebP files. The second measures frame timing. The third adds the render graph, reflections and optional card modules. Omit `--hardware` for SwiftShader. The last command requires an unpacked showcase scene containing `index.html` and `chunks/`.

```sh
node tests/adaptive_probes.mjs --hardware --images /tmp/rails
node tests/adaptive_probes.mjs --hardware --timings
node tests/adaptive_probes.mjs --hardware --extended
node tests/local_lighting_webgpu.mjs --hardware --adaptive --sector /path/to/lower-sector
```

The test checks actual occupied raw slots, correspondence with both filtered history images, depth validity, quota changes, quality switches, resize, release and absence of direct light on the test rails. The Lower Sector report includes both error reductions and bright outliers to help evaluate changes on other adapters.
