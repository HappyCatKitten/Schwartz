# Visibility-buffer shading for streamed geometry

The optional `visibility_buffer` module adds a WebGPU material resolve to [GPU virtual geometry](gpu_geometry.md). It can save work where many layers of textured opaque meshes cover one another. Simple views can cost more because this mode pulls vertices from storage, writes an extra identity texture and runs a full-screen resolve. Start with it off and measure in the game.

The experimental [microtriangle rasterizer](microtriangles.md) can generate the same IDs in compute for small opaque triangles. Its additional passes currently cost more than hardware visibility on the measured scenes.

## Enable it

Build a Windward SDK with WebGPU-compatible effects. The feature pulls in `gpu_geometry`, `webgpu` and `virtual_geometry`. Its JavaScript controller, WGSL and public methods are omitted from builds without the module.

```sh
python3 build.py --game games/windward/game.toml \
    --modules visibility_buffer,upscale,textures,texture_stream,shadows \
    --sdk-only --compact --sdk dist/visibility.mjs
```

With a live engine and mounted mesh archives, enable the new mode before drawing. The separate hierarchical Z switch is optional.

```js
game.setGpuGeometry(true, true)
game.setVisibilityBuffer(true)
game.draw(0)
console.log(game.visibilityBufferStats())
const cut = await game.readGpuGeometry()
if (cut) console.log(cut.triangles, cut.occluded)
game.setVisibilityBuffer(false) // release the extra workspace
```

* `enabled` is the requested mode on WebGPU. `active`, `frame` and `reason` describe the latest primary pass. WebGL 2 bypasses the mode and reports an inactive state. Native builds retain their ordinary geometry path.
* `candidatePages` counts distinct page payloads in the resident plan, including ancestors that the GPU can select. `indirectCalls` includes empty commands. `resolveCalls` counts the additional full-screen operation separately from the original engine counters. The asynchronous `readGpuGeometry()` reports the selected set before rasterization.
* `width`, `height` and `idBytes` describe the identity attachment at internal resolution. `workspaceBytes` adds its size to the reserved `atlasBytes` and `rowBytes`. These allocations are separate from the mesh cache and depth hierarchy. `pageBytes` counts the current plan's live payload. `copiedBytes` counts GPU-to-GPU page copies and `uploadBytes` counts CPU row-table traffic for this pass. Normal rendering performs no readback.

## How it works

1. The [host](../web/visibility-buffer.js) mirrors the current plan's candidate pages into one bounded GPU storage buffer. A per-upload revision catches remounts, smaller replacements and recycled mesh handles. New pages reuse available ranges or append until the buffer fills, then it repacks the current working set. The map contains one 16-byte address record per reserved instance row. It reuses unchanged maps and payloads across frames.
2. The [ID shader](../web/gpu/visibility-buffer.wgsl) runs the existing geometry commands after detail selection and any depth culling. Their first four words double as nonindexed indirect arguments because the three base offsets are zero. Vertex invocations pull their own index and compute a triangle number from the corner number. This works without an optional primitive-index feature. The rasterizer uses the same invariant positions, depth precision, strict depth comparison and draw order as the indexed path.
3. Each covered sample stores two unsigned words in `rg32uint`. The first is `1 + ((slot << 18) | page)`, with zero reserved for clear pixels. The second is `(compactedRow << 16) | triangle`. These fit the planner's 8,192 row and archive's 65,536 triangle limits. Row indices apply only to the current frame.
4. The resolve fetches the actual three vertices and the selected instance, including debug tint and motion tags. It solves for perspective-correct interpolation in homogeneous coordinates, so a triangle crossing the eye plane needs no division by a vertex's clip W. Helper samples evaluate the same triangle on neighboring pixel centers for triplanar and streamed UV gradients. The [shared material function](../web/gpu/geometry.wgsl) writes all three usual G-buffer attachments.
5. The ordinary solid pass reuses the resulting depth. Direct geometry drawn later can still cover resolved pixels. Terrain, secondary views, shadow maps and temporal history keep their normal paths. A frame without an eligible primary page list bypasses the mode. An incompatible draw order, unsupported page, synchronous setup failure, target above 16,777,216 pixels or page mirror above the lesser of 64 MiB and the device storage limit falls back to the indexed path. Device loss still uses the normal WebGPU recovery path.

## Reproduce the checks

Run the [browser regression](../tests/visibility_buffer.mjs) from the repository root with Node.js, Playwright and a Vulkan-capable Chromium browser. `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` can select an executable and Playwright's module entry point. The script builds a temporary SDK if no file is supplied. The default uses software WebGPU. The hardware option rejects a software adapter.

```sh
node tests/visibility_buffer.mjs
node tests/visibility_buffer.mjs --hardware --benchmark dist/visibility.mjs
```

The 29 paired captures passed on AMD RDNA 2 and SwiftShader. Each pair checked selection masks, history, commands, exact object and motion bytes, output colors and G-buffer material error against the indexed path. The test reads the identity texture and checks every occupied pixel against the selected logical page, row and triangle range. Isolated meshes also have to match the selected actor at every pixel. Cases include identical-depth replicas, a partial occluder, a camera reversal, triangles crossing the near plane, moving actors at 100%, 67% and 50% scale, a UV tile, remounting and a forced storage refusal.

At 768 × 432, the settled Windward view on AMD selected 166,131 triangles across 227 page placements. The ID texture contained 19,994 distinct row and triangle pairs across 93 logical pages before direct solids. The extra workspace used 11,051,008 bytes, including an 8 MiB page buffer. Steady frames copied zero page or row bytes. The rendered RGB root-mean-square difference was 0.084 on the 0–255 scale for this view. The worst frame RMS across all cases was 0.232 on AMD and 0.636 on SwiftShader. Shader interpolation differs slightly from the rasterizer, especially on thin triangles. Individual channel differences reached 71 on AMD despite the low average error.

## Timing

The table uses the median of three headless browser launch medians on AMD RDNA 2, at 768 × 432, quality 2, shadows on, temporal jitter and hierarchical Z off. Each path warms for 24 frames. Twelve alternating pairs of 24-frame batches then measure wall time per frame including CPU submission and waiting for the GPU once per batch. These timings exclude display refresh and diagnostic readback. The streamed view settled at a 1.75 px target with a 384-page budget. Both synthetic layouts use the real Windward outcrop archive.

| Scene | Submitted triangles | Indexed ms/frame | Visibility ms/frame | Change |
| --- | ---: | ---: | ---: | ---: |
| Windward roots | 45,146 | 0.640 | 0.696 | +8.8% |
| Windward streamed | 166,131 | 0.765 | 0.837 | +9.5% |
| 220 exposed outcrops | 140,360 | 0.840 | 0.919 | +9.4% |
| 16 textured layers, back to front | 10,208 | 1.121 | 0.627 | −44.1% |

Only the deliberately layered stress case benefited here. The other views had enough visible surface that the extra buffer and interpolation work cost more than the saved shading. The layered case held 145,502 samples from just 186 winning triangles. The benefit varies with material cost, submission order and GPU. A separate set of runs under concurrent load had highly variable queue waits, so the table reports the isolated runs.
