# The roof outside the camera

The [WebGPU regression](../../tests/geometry_views.mjs) renders one [folded metal roof](../../examples/geometry_views_roof.rs) over a reflecting pool. The main view starts with both roof and reflection visible. The camera pitches down and narrows its field of view over 16 draws. The roof leaves the main view on draw 15. All 16 reflected roof pixel counts matched the full-resolution control with [shared residency](../../docs/virtual_geometry.md#share-detail-across-views).

One generated mesh supplies all three runs. The control packs all 3,328 triangles into one page. The other runs use a 63-page hierarchy with an 832-triangle root. They use the same SDK, identical settings, a frozen clock, no temporal accumulation and zero pixel error target. Only `setGeometryViews` changes between before and after.

## Offscreen results

[Measured on AMD RDNA 2 with hardware WebGPU](views.json) at 960 × 540. The primary view used GPU traversal while the roof was visible. Each column counts pixels differing from the one-page control after streaming settles.

| Attachment | Camera only | Shared views | Shared after flush |
| --- | ---: | ---: | ---: |
| Final RGBA | 16,568 | 0 | 0 |
| HDR reflection | 4,394 | 0 | 0 |
| Near shadow depth | 15,901 | 0 | 0 |
| Six-face probe | 8,180 | 0 | 0 |
| Reflected roof silhouette | 30 | 0 | 0 |

Differences are counted per pixel across all components, with thresholds of 0.001 for HDR and 0.00001 for sampled shadow depth. Other attachments use exact comparisons. The shared cases also require **zero maximum absolute difference** in every attachment, including the initial visible pose. The silhouette comes from the reflected actor ID. It covered 5,314 pixels after the roof left the camera.

Flushing all 62 optional pages and restarting the probe while the roof stayed offscreen forced 401,861 bytes of new reads. The three secondary classes then shared 62 optional pages. Both warm and cold runs used 604,608 bytes of geometry buffers including the root. A second visible copy in a separate archive competed for 64 total slots at two uploads per draw. The camera retained all 3,328 triangles. One secondary refinement was denied.

This isolates one rigid mesh, a near cascade and a controlled route. The measurements describe correctness on one adapter. They do not measure throughput or distant-cascade image quality.

## Repeat

Use the engine's Rust and WebAssembly toolchain, Python 3, Node, Playwright and a recent Chromium build supporting WebGPU, Float16Array and Uint8Array.toBase64. The browser test serves the SDK and the two archives locally through Playwright request interception. Use a fresh output directory.

```sh
cargo test --lib --features geometry_views,instancing,probes,shadows,water,webgpu,gpu_geometry -j 1
cargo run --example geometry_views_roof --features clusters -- dist/roof
python3 build.py --compact --modules webgpu,geometry_views,gpu_geometry,geometry_residency,geometry_traversal,water,shadows,skies,probes,bloom --sdk-only --sdk dist/roof/sdk.mjs
node tests/geometry_views.mjs --hardware --sdk dist/roof/sdk.mjs --fixture dist/roof --out dist/roof/run
node tests/geometry_views.mjs --review dist/roof/run/views.json --summary dist/roof/summary.json
```

Set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` for a custom browser and Playwright entry point. Omitting `--hardware` requests SwiftShader for debugging. Use `--check-inputs` with `--sdk` and `--fixture` for an offline input check.

Compare `before-hidden-final.png` and `after-hidden-final.png` against `full-hidden-final.png`. These PNGs store the unmodified final readback. The separate `-mirror.png` previews display linear HDR with a fixed mapping of `(L / (1 + L))^(1 / 2.2)`. Measurements use the original HDR samples. The local report includes adapter details, input hashes, budgets and frame counts. The checked-in summary omits build-specific identifiers.
