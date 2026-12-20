# Sampling small emitters

Use `card_guides` when a few luminous surfaces contribute much of the room’s indirect light. A 25 cm sign four metres from a wall covers only a small fraction of its visible hemisphere. At six rays per frame a probe can miss that sign for many frames and then record a bright spike.

The optional module directs up to a third of each diffuse probe’s rays towards captured emitters. It keeps the original ray count, tests the actual scene for hits and leaves the reflection path unchanged. Lightwell’s eight panels fit the guide table. The Lower Sector test capture has 391 separate groups, so it uses the original hemisphere sequence.

## Enable it

Add `card_guides` to the build. It brings in `surface_cache`. No new bake or frame API is required.

```sh
python3 build.py --compact --modules webgpu,levels,card_guides,card_occluders,reflections \
    --sdk-only --sdk target/room.mjs
```

Install an ordinary [SCCARDS1 capture](card_cook.md) through `engine.setSurfaceCache(cards)`. [Moving shutters](card_occluders.md) can interrupt the rays. The module also works with static geometry only.

## Sampling and limits

On upload, Rust groups adjacent luminous texels by connected cards in a shared projection plane. It keeps up to eight rectangles ranked by covered area and emitted intensity. Each rectangle includes the small intersection tolerance used by the card trace. The renderer reverts to cosine sampling if the rectangles represent less than 60% of the capture’s total emissive power after accounting for the fraction of each rectangle occupied by light.

At each probe, the receiver orientation, projected emitter area, range and flux determine the selection probabilities. The renderer staggers the change in sample allocation across probes when an emitter fades or moves out of range. Diffuse probes continue to sample the rest of the hemisphere.

For each ray, the shader computes the density of every rectangle along its direction, including overlapping ones. It converts uniform area density to solid angle density by multiplying by squared distance and dividing by the absolute cosine at the emitter. Multiple importance sampling combines that mixture with the ordinary cosine hemisphere density. Both kinds of ray use the same screen and world queries, including occluders, direct and indirect radiance, and the same peak-energy bound.

The rectangles come from the capture’s emission channel. Reflections, dynamic lamps and moving objects may contribute to a ray, but do not become new proposals. The support check is a heuristic. Large or hidden emitters can still divert rays from other parts of a scene. Compare with the feature disabled when tuning a new level.

The GPU table is a separate 256-byte uniform, binding 2 on OpenGL and WebGL or binding 108 on WebGPU. It adds no texture samplers or render passes. Extraction runs once per successful capture install.

## Repeatable check

Run the following from the repository root with Playwright, Python, Rust and the Wasm target available.

```sh
cargo test --locked --offline --no-default-features --lib --features card_guides render::cache::
node tests/card_guides.mjs
node tests/card_guides.mjs --hardware
```

The [browser test](../tests/card_guides.mjs) builds two SDKs, one with each sampling strategy. It can also take two SDK paths in baseline then guided order. It reads raw and filtered scene-linear probes in WebGL 2 and WebGPU, first with a square off-camera emitter and then with a wall obscuring half the light. The reference uses numerical integration of the projected area on the diffuse plane. The `matched` metric rescales the measured result to the same total energy as the reference before computing signal-to-noise ratio. This separates the change in noise from any shift in average brightness.

A local AMD Radeon integrated GPU run used 640 × 360 pixels, quality 2, 16 warmup frames and 96 measured frames. Both browser renderers returned the following filtered results.

| View | Energy ratio, baseline → guided | Energy-matched SNR | Frame difference RMS |
| --- | ---: | ---: | ---: |
| Clear emitter | 85.49% → 100.41% | 3.30 → 42.83 dB | 0.000676 → 0.00000864 |
| Partly occluded | 84.42% → 100.38% | 2.92 → 31.24 dB | 0.000473 → 0.00000645 |

When timestamp queries are available the hardware test also reports the first quartile, median and third quartile in milliseconds for the isolated screen-probe pass. The timing excludes the other rendering passes, presentation and test readbacks. Results vary with scene content and hardware.
