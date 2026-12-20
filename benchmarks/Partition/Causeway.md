# Causeway crossing and return

Two copies of the same elevated track stand 786,432 metres apart. The camera moves sideways in eight 7.8125 mm steps at each location. A second route follows an inspection carriage across signed cell boundaries, then back home. The test gates payload reads so both modes see the same missing cells at arrival.

The [hardware run](causeway.json) used Linux, Vulkan and WebGPU on AMD RDNA 2 at 960 × 540. The two arms use the same release SDK and pack. The control uses ordinary proxies and absolute float cameras. The second arm enables [linked proxies and a local origin](../../docs/partition.md#keep-a-crossing-continuous). It also checks the carriage separately. The figures below describe a controlled visual test, with no frame rate inference.

| Measurement | Control | Linked |
| --- | ---: | ---: |
| Nine matched local and remote poses, mean absolute RGB error | 12.8795 | 0 |
| Distant steps producing no pixel change | 7 of 8 | 0 of 8 |
| Waiting for three ranges versus fully loaded, mean absolute RGB error | 3.0448 | 1.3078 |
| Camera return, differing pixels | 0 | 0 |

Errors average absolute differences across 8-bit RGB channels, excluding alpha. At the third step, the distant camera differs from its local reference at 515,371 pixels in the control and zero with rebasing. Waiting still differs from settled detail. Directory support covers the deck, lights and shadows while small markings and payload-only lighting contributions load. There are 18 solid supports among 22 promoted proxies. At the settled pose there are three detailed, two medium and six horizon cells.

A single carriage retained its source key over 15 sampled positions. Its original cell went from detail to proxy to horizon to culled. A hide and restore while that cell was absent also worked. Returning to the original pose reproduced every pixel. Gameplay tests separately exercise standing support, collision replacement and lighting atlas equality for matching surrogate geometry.

The camera and carriage tests use exact anchors with local mesh vertices. SCPART v1 cannot store arbitrary sub-centimetre world centres this far out. The Rust suite includes a 4.24 m offset that rounds to 4.25 m in storage, then tests precise runtime placement and movement.

## Reproduce

From the repository root with Node 24, Playwright and a hardware WebGPU browser available, run

```sh
cargo test --lib --features partition,levels,renderer,gameplay,radiance,shadows
mkdir -p target/causeway
cargo run --example causeway --features partition,levels -- \
    target/causeway/world.scw target/causeway/world.scpart
python3 build.py --sdk-only --sdk target/causeway/sdk.mjs \
    --level target/causeway/world.scw --partition target/causeway/world.scpart \
    --modules webgpu,shadows,occlusion,bloom,skies,indirect,radiance --compact
node tests/showcase/causeway.mjs target/causeway/sdk.mjs \
    target/causeway/world.scpart target/causeway/captures
```

Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` to an installed executable or Playwright entry point when needed. The [runner](../../tests/showcase/causeway.mjs) rewinds the visual clock, disables temporal antialiasing and reads the submitted surface directly. The recorded SHA-256 frame hashes cover RGBA8 bytes before PNG encoding. Build and driver differences can change hashes. The assertions compare the two districts and return poses within the same run.
