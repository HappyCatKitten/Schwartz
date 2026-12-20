# Imported surfaces on WebGPU

`surfaces` uses the same [material pack](surfaces.md) and Rust table validator on WebGL 2 and WebGPU. `landscapes` adds painted ground, HDR panoramas and sky irradiance. `canopy` adds thin-sheet light transmission, anchored wind and filtered leaf coverage. Use `instancing` for repeated models and `visibility_buffer` for the optional triangle-ID pass over streamed geometry.

```sh
python3 build.py --compact --sdk-only --sdk dist/imports.mjs \
  --modules levels,webgpu,canopy,instancing,shadow_pages,upscale,indirect,reflections,visibility_buffer
```

```js
import {createEngine} from "./imports.mjs";
const engine = await createEngine(canvas, 0, {backend:"webgpu"});
engine.loadLevel(stage);
await engine.mountSurfaces(pack, readFile);
for (const {slot, data} of streamedTiers) await engine.mountDetailGeometry(slot, data);
engine.mountInstances(placements);
engine.setCanopy({motion:1, speed:1, transmission:1, edge:1});
engine.setGpuGeometry(true, true);
engine.setVisibilityBuffer(true);
engine.draw(0);
```

Here `stage` contains SCWORLD bytes, `readFile` returns the bytes for a relative pack path and `placements` is a Float32Array of 16-float instance records. Install streamed near tiers after the base meshes and before placements. A level without placements can mount an ordinary virtual actor mesh with `mountGeometry` instead.

## Rendering and limits

- Surface mounting decodes up to four images at once by default. Adding [jobs](jobs.md#surface-uploads) enables two asynchronous decode slots and a 4 MiB upload burst limit. A failed upload preserves the current texture set. The host swaps the validated table and all image arrays together after the GPU queue finishes.
- The normal mip chain filters metallic linearly and broadens the GGX lobe from the unresolved normal spread. Foliage transmission is calibrated before mip generation. Each mip then receives its own independent coverage correction.
- The fourth geometry attachment carries baked light, sky transfer, plant transmission or the [emitted colour of an unbaked surface](surfaces.md). Material flags, lightmap rectangles, decals and mirrored instance transforms are shared by indexed rendering and the WebGPU visibility resolve. Builds without `surfaces` omit this attachment and the surface loaders.
- The depth prepass and visibility ID shader alpha-test the same mask as the primary material pass. Shadow masks use stable thresholds. A displaced vertex can extend beyond static bounds, so hierarchical depth culling is skipped on page lists with potential wind or cable motion. Imported packs use hardware rasterization even when the optional software microtriangle path is included.
- The visibility resolve reconstructs UV and world gradients on the winning triangle. It estimates subpixel roughness from interpolated geometric normals plus the baked normal mip chain. The indexed pass also measures the final perturbed normal across the fragment quad. Small roughness and highlight differences are expected near grazing angles. Check `engine.visibilityBufferStats()` and `engine.gpuGeometryStats()` for actual activation and fallback reasons.

## Reproduce the checks

Use a Rust toolchain, the WebAssembly target, Python, Node.js and Playwright with Chromium. `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` can select an existing browser binary and Playwright module. The test generates a small scene and runs the Rust cooker. All generated files go in a temporary directory.

```sh
node tests/surfaces_gpu.mjs
node tests/surfaces_gpu.mjs --hardware
node tests/surfaces_gpu.mjs --hardware --work /path/to/sector
```

The first two runs use SwiftShader and a hardware adapter respectively. They compare the presented color and all four deferred attachments between indexed WebGPU and visibility rendering. The fixture checks cutouts against a solid backdrop, projected decals, actor-specific lightmaps, independent emission on stationary and moving panels, plant transfer, odd-size normal mips, failed-load recovery and visibility workspace release. Pass `--sdk path/to/imports.mjs` to test an existing SDK that includes the modules above.

The optional `--work` reads the cooked Cove stage, its compact material set, instance field and four near-tier archives in `cove/cooked/geometry`. On an AMD RDNA 2 adapter this view exercised 90 candidates, 45 indirect calls, hierarchical depth and one material resolve. Lower Sector, Smuggler’s Cove and Namaqualand also rendered with compact and full material sets. These checks cover material and geometry paths. The selected effects and scene presets determine the final lighting.
