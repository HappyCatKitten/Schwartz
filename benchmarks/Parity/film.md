# WebGPU replay evidence

Each route contains 1,200 consecutive 1920 × 1080 frames. The offline output runs for 20 s at 60 Hz. FFmpeg encodes H.264 at CRF 17. The source player, renderer settings and time step match the [camera checks](route.md). This capture does not measure live frame rate.

[Recorded verification](film-verification.json) covers all 2,400 frames in the two films. Every packet carries the expected presentation timestamp and duration. No adjacent thumbnail repeats, and the largest image changes coincide with the two camera cuts.

| Capture | Full movie bytes | Distinct raw frames | Archived stills matched | Repeated prefix matched | Largest change at frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Street | 35,112,072 | 1,200 | 7 of 7 | 60 of 60 | 720 |
| Bridge | 31,140,483 | 1,200 | 7 of 7 | 60 of 60 | 600 |

For each route the full render records a SHA-256 digest of every raw RGBA8 frame before encoding. A separate browser run repeats all frames 0 through 59 in order. The checker compares all 60 hashes from the repeat, all seven archived stills per route ([Street](street-replay.json) and [Bridge](bridge-replay.json)) and the 48 archived telemetry records. The 60-frame sample covers the beginning of each path. The earlier stills cover the light and cut. The remaining frames lack a second raw readback.

Run with Python 3.12, NumPy, Node 24, Playwright, a hardware WebGPU device and FFmpeg with libx264. Use separate fresh output directories and follow [the browser setup](manifest.md). The player index and all referenced chunks must match the archived replay.

```sh
P=benchmarks/Parity
RUN=$(mktemp -d)
for name in street bridge
do
  node "$P/replay.mjs" --site "$SITE/scenes/lower-sector" --route "$name" --film --out "$RUN/full"
  node "$P/replay.mjs" --site "$SITE/scenes/lower-sector" --route "$name" --film --until 59 --out "$RUN/repeat"
done
python3 "$P/film_report.py" --full "$RUN/full" --repeat "$RUN/repeat" > "$RUN/verification.json"
```

The film path permits one upload in flight while reading the following frame. The local server requires each frame index in order and verifies the byte length. It passes the same byte buffer to its hash function and FFmpeg. A document policy restricts the film page to local resources and avoids passing multi-megabyte request bodies through the browser debugger.

The checker verifies every presentation timestamp in the MP4, decodes all frames and inspects 160 × 90 grayscale thumbnails for blank or adjacent duplicate frames. H.264 is lossy. Compare the raw readback hashes for exact matches. Exit code 2 reports any pixel or telemetry discrepancy. Keep the videos and complete per-frame hash logs outside the repository.
