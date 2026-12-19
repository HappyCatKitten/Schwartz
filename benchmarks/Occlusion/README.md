# Occlusion image comparisons

[WebGL2 results](browser.json) · [Native results](native.json) · [Depth hierarchy and CPU benchmark](../../docs/occlusion.md)

The scene places a blue wall in front of 21 spheres. Several spheres can disappear from the draw list behind the solid wall. A narrow opening must still reveal the red sphere in the centre. Each test renders the same scene twice, first with occlusion disabled, then enabled. It compares all colour bytes and checks the draw counters. A blank image or a culling pass that never skips anything would fail the test.

| Path | Internal pixels | Compared 640 × 360 frames | Compared pixels | Changed bytes |
| --- | --- | ---: | ---: | ---: |
| WebGL2, temporal AA off | 640 × 360 | 9 | 2,073,600 | 0 |
| Linux, temporal AA off | 640 × 360 | 11 | 2,534,400 | 0 |
| Linux, temporal upscaling at 75% | 480 × 270 | 5 | 1,152,000 | 0 |
| Linux, temporal upscaling at 50% | 320 × 180 | 5 | 1,152,000 | 0 |

These are comparisons within each backend. The browser reads RGBA from WebGL2. Linux reads RGB from the headless player's output. The counts cover the captured frames only. They do not measure frame rate or establish correctness for all possible views.

## What changed in the draw list

Representative results at full resolution on both paths are shown below. The triangle totals count the main pass.

| Camera or wall pose | Hidden objects | Triangles with culling off | Triangles with culling on |
| --- | ---: | ---: | ---: |
| Solid wall | 15 | 48,408 | 13,848 |
| Rotated wall | 15 | 48,408 | 13,848 |
| Two panels with a 4 cm gap | 12 | 48,420 | 20,772 |
| Wall shifted to one side | 6 | 48,408 | 34,584 |
| Wall crossing the near plane | 0 | 48,408 | 48,408 |
| Camera beyond the wall | 0 | 34,584 | 34,584 |

The [browser test](../../tests/occlusion_web.mjs) uses a single engine instance. It cuts the camera, rotates and moves the wall, and hides it. Changing the view without resetting culling between poses checks that earlier coverage cannot leak into a later frame. Follow the [WebGL2 instructions](../../docs/occlusion.md#repeat-the-webgl2-image-check) to repeat the run.

The [Linux driver](native.py) generates SCWORLD v1 levels in a temporary directory. It adds a 2.5 cm opening centred between grid boundaries and a foreground sphere. The opening exposes the red sphere at display pixel (323, 180). The moving case uses the gameplay `HOVER` behaviour with 4.3 m amplitude and a one-second period. The player runs at a fixed 1/60 s per frame. Separate runs capture frames 15, 30 and 45 to verify both side poses and the return across the centre. At reduced resolution, the static cases run for eight frames to exercise temporal history.

## Repeat the Linux check

Use Python 3.11 or newer, stable Rust and the [Linux player's](../../native/main.rs) graphics dependencies, including EGL. Run from the repository root. The following commands build two players from the same source and write a fresh report.

```sh
cargo build --locked --offline --release --no-default-features \
    --features desktop,levels,gameplay,occlusion --bin schwartz-player \
    --target-dir target/occ-full
cargo build --locked --offline --release --no-default-features \
    --features desktop,levels,gameplay,occlusion,upscale --bin schwartz-player \
    --target-dir target/occ-temporal
python3 benchmarks/Occlusion/native.py target/occ-full/release/schwartz-player \
    --temporal target/occ-temporal/release/schwartz-player > target/occlusion.json
```

Omit `--temporal` and its path to check only full resolution. Add `--captures target/occ-images` before the redirect to retain each generated level and both binary PPM images. Choose a new directory each time. The driver invokes the stock player with and without `--no-occlusion` and fails on any RGB mismatch. The report stores a SHA-256 digest of the common RGB bytes for each pair. The two recorded Linux runs produced identical reports on the same machine. Different GPUs and graphics drivers can produce different digests.
