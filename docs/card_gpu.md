# Surface lighting in WebGPU

The optional `surface_cache` module works with the WebGPU geometry renderer and the WebGL 2 renderer. Both use the same [static capture](card_cook.md), lighting state, quality settings and update rules. Reflections require the separate `reflections` module.

## Try Lightwell

From the checkout, build one of the following offline pages. The [builder](../examples/card-room/pack.py) needs Python 3.11+, Cargo and the `wasm32-unknown-unknown` target. Its scene and textures require no downloads.

| Command | Output | Renderer |
| --- | --- | --- |
| `python3 examples/card-room/pack.py` | `dist/card-room/index.html` | WebGL 2 |
| `python3 examples/card-room/pack.py --auto` | `dist/card-room/auto.html` | Hardware WebGPU when available, otherwise WebGL 2 |
| `python3 examples/card-room/pack.py --webgpu` | `dist/card-room/webgpu.html` | WebGPU required, including software adapters for testing |

Supply an output path to override the filename. Open the file directly in a compatible browser or run `python3 tools/serve.py dist/card-room --port 8000` and open [the automatic version](http://127.0.0.1:8000/auto.html). Use HTTPS for public WebGPU hosting. The auto profile chooses its backend during startup. The GPU test opens an independent context with the same backend.

Drag **Shutter** across the emitters. A [moving box](card_occluders.md) blocks the rays while the open-room capture stays loaded. Switching the **Centre lamp** updates just the cards within its old and new bounds. **See lights** reverses the camera so the off-screen sources become visible. **Compare** shows both world contributions disabled on the left and the selected mix on the right.

## Use a capture

Build a game SDK with `--modules webgpu,surface_cache,reflections` and its matching `--level`. Use `gpu_geometry` or `visibility_buffer` in place of `webgpu` to add GPU page selection or material resolve. For example, after loading a level into `engine`, use the following calls.

```js
engine.setSurfaceCache(new Uint8Array(await response.arrayBuffer()))
engine.configureSurfaceCache({diffuse: 1, specular: 1, emission: 1, view: 0})
engine.draw(0)
console.log(engine.lightingStats().surfaceCache)
```

`diffuse` and `specular` range from zero to one. `emission` scales captured emission from zero to 128. For a test with the CPU radiance grid disabled, call `engine.setRadiance(false)`. Remove the capture with `engine.setSurfaceCache(null)`. This releases the large textures and resets history. A rejected upload leaves the previous capture intact.

| Quality | Probe spacing | Rays per settled frame | Rays after a cut or light edit | World gloss |
| --- | ---: | ---: | ---: | --- |
| 0 | Off | 0 | 0 | Off |
| 1 | 12 px | 4 | 8 | Off |
| 2 | 10 px | 6 | 12 | Half resolution |
| 3 | 8 px | 8 | 16 | Half resolution |

Spacing uses internal render pixels. Diffuse probes require positive scene bounce. Diagnostic `view` values show the normal image (0), incident diffuse probes (1), traced world reflections (2), projected surface coverage (3) or relit cards (4). A diagnostic can force its corresponding path at quality 1. View 2 requires `reflections`.

## Passes and verification

The renderer keeps the uploaded card atlas in its original row order. The lit RGBA8 atlas stores square-root RGB mantissas and a shared exponent. The normal atlas retains the fractional projected area. Probe rows count upwards from the bottom of the view to keep the last partial tile and angular sequence consistent across APIs. Screen depths and G-buffer coordinates use WebGPU's top-left origin. Reprojection rejects inconsistent previous eye depth before blending valid samples. Glossy rays use the remaining weight after the screen reflection, replacing the same Fresnel-weighted environment term once.

The relight pass clamps each component to [0, 255] and picks the first eighth-stop scale above the brightest component, with a minimum scale of 2⁻¹⁶ and a maximum of 255. To inspect slot 54 in linear light, read each RGBA byte quartet independently before averaging.

```js
const scale = Math.min(255, 2 ** ((a - 160) / 8))
const linear = [r, g, b].map(x => (x / 255) ** 2 * scale)
```

An alpha byte of zero marks an absent sample. Valid black has alpha 32 and can block a ray. Coverage comes from slot 52, blue. The wide glossy filter reads coverage for each neighbour inside that card. This reuses the same textures and samplers. The previous per-channel logarithmic encoding rounded all radiance below 0.01093 to black.

For a direct precision and coverage check, run `node tests/card_range.mjs` with Playwright, or add `--hardware` for a native adapter. WebGPU and WebGL 2 on AMD RDNA 2 both measured a maximum absolute component error below 0.45% of the peak channel or the minimum scale, whichever was higher. The sweep includes black, 5,268 low-light component samples and saturation at 255. A partly covered emitter with a coverage byte of 93 gave 49.8% of the full transfer, matching the tracer’s smooth coverage weighting.

In a Lower Sector daylight comparison against a temporary RGBA16F direct atlas, 696,561 direct texels had nonzero light. All survived the encoding, up from 425,334. The sum of absolute RGB errors divided by the summed reference RGB fell from 8.63% to 0.225% in the direct atlas, and from 4.16% to 0.137% after four diffuse transfers. At quality 2 and 768 × 432, those extra transfers changed the Street view by 0.0368 of a display code on average, close to the reference change of 0.0369. Dark surfaces attenuate light on each reflection.

**GPU test** runs the [browser checks](../tests/card_gpu.mjs) on WebGPU or the [original checks](../tests/card_room.mjs) on WebGL 2. Only explicit tests read back HDR targets. In a WebGPU test harness, call `await verifyCardGpu(sdk, {open, closed})`. Each room contains `level` and `cards` as uncompressed byte arrays. The suite also accepts an optional third argument `{geometry: [[slot, bytes], ...]}` with matching Lightwell mesh archives for a visibility-buffer SDK. Slot 0 is the circular disk and slot 2 the metal trim.

Checks isolate diffuse and glossy response, lamp edits, preservation of unaffected texels, off-camera shadows, shutter occlusion, metadata rejection and texture release. They also seed valid and invalid history depths in the dark room, verify the expected eye depths in three probe rows, resize the targets and switch quality from zero through full rendering. The measurements use scene-linear light before tone mapping. They do not measure display colour accuracy or promise a frame rate.

## Reproduce the Lower Sector precision comparison

Use a local [showcase build](../examples/showcase/REBUILD.md) with the current WebGPU renderer and `radiosity`. The test needs Cargo, Python 3.11+, Node 20+, Playwright and a recent Chromium with WebGPU and `Float16Array`. Set `SCHWARTZ_PLAYWRIGHT` to an external Playwright module or `CHROME_BIN` to a custom browser if needed.

```sh
python3 tests/showcase/card_precision.py --site dist/site/scenes/lower-sector > precision.json
```

The [test](../tests/showcase/card_precision.py) reads the stage and material proxies from local chunks. It builds a temporary copy of the native cooker, records the linear emission before packing and creates original and precise one-card bakes. It checks all RGB bytes for compatibility and measures emission quantization independently. Use `--emission-only` for this CPU test without a browser. The full command also runs [five WebGPU formats](../tests/showcase/card_precision.mjs) in isolated pages using the same installed player, Street and Bridge cameras, daylight, quality 2 and a frozen clock. The test does not write to the site. GPU checks request hardware by default. Use `--software` to opt into SwiftShader.

| Variant | Direct atlas | Source emission |
| --- | --- | --- |
| `log8` | Previous logarithmic RGB | Original RGB |
| `shared` | Shared exponent | Original RGB |
| `precise` | Shared exponent | RGB and optional residual |
| `fp16Direct` | Linear RGBA16F | Original RGB |
| `fp16Both` | Linear RGBA16F | Linear RGBA16F |

The legacy comparison restores only the old quantizer. Other shading and coverage rules remain constant. Each view records the mean absolute change in displayed 8-bit RGB between zero and four diffuse transfers. The targets report the number of nonzero pixels, mean linear RGB and relative L1 errors against `fp16Direct` and `fp16Both`. Target 54 is direct light, 59 stores four transfers, 10 is the half-resolution incident diffuse estimate and 19 is the composite scene. Both references retain the same ray budget, geometry and 255 radiance ceiling. They measure quantization error and do not establish absolute lighting accuracy.

With the original material table and the FP16 source and direct reference, the direct atlas error at Street was 9.74% for `log8`, 1.42% for `shared` and 0.407% for `precise`. After four transfers, the errors were 4.90%, 0.963% and 0.257%. Different camera settings, shaders or scene bakes can change these figures. Each run prints the stage SHA-256 digest and browser version with its measurements.
