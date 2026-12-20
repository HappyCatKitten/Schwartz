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

The renderer keeps the uploaded card atlas in its original row order. The lit atlas stores log radiance and fractional projected area in RGBA8. Probe rows count upwards from the bottom of the view to keep the last partial tile and angular sequence consistent across APIs. Screen depths and G-buffer coordinates use WebGPU's top-left origin. Reprojection rejects inconsistent previous eye depth before blending valid samples. Glossy rays use the remaining weight after the screen reflection, replacing the same Fresnel-weighted environment term once.

**GPU test** runs the [browser checks](../tests/card_gpu.mjs) on WebGPU or the [original checks](../tests/card_room.mjs) on WebGL 2. Only explicit tests read back HDR targets. In a WebGPU test harness, call `await verifyCardGpu(sdk, {open, closed})`. Each room contains `level` and `cards` as uncompressed byte arrays. The suite also accepts an optional third argument `{geometry: [[slot, bytes], ...]}` with matching Lightwell mesh archives for a visibility-buffer SDK. Slot 0 is the circular disk and slot 2 the metal trim.

Checks isolate diffuse and glossy response, lamp edits, preservation of unaffected texels, off-camera shadows, shutter occlusion, metadata rejection and texture release. They also seed valid and invalid history depths in the dark room, verify the expected eye depths in three probe rows, resize the targets and switch quality from zero through full rendering. The measurements use scene-linear light before tone mapping. They do not measure display colour accuracy or promise a frame rate.
