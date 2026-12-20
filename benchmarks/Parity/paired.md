# Two renderers on one timeline

[Play Street](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/reel-street) · [Play Bridge](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/reel-bridge) · [Street samples](street-film.json) · [Bridge samples](bridge-film.json) · [Browser repeat tests](film.md) · [Measured performance](https://happycatkitten.github.io/Schwartz/extras/quality.html#performance/street)

The left half comes from the packaged UnrealGame. The right half comes from the archived Schwartz WebGPU player. Both rendered 1,200 successive 1920 × 1080 frames. Source assets and camera scripts are common to the two runs. The cameras move on the same simulation timeline. Lighting, material response, sky and exposure still differ. The cut is easiest to see by selecting **Camera cut**, then stepping back one frame.

Each film takes longer to capture than to play. A fixed 60 Hz simulation advances once per recorded frame, with no interpolation. To keep the clocks together on the web, [the pairing script](pair_films.py) packs the two downscaled views into one 1920 × 540 H.264 file. Each half has 960 × 540 pixels. The controls select a half without switching files. The browser may skip decoded video frames during playback. The published film is for viewing. Measurements use the original buffers before video encoding.

## Repeatability

A separate WebGPU invocation repeated the first 60 frames of each route. All 120 RGBA digests matched, as did all 14 previously retained stills. The [full verification](film-verification.json) covers the packet timeline, thumbnail changes and telemetry samples. A 60-frame sample does not prove a full repeat.

The packaged game returned different pixels across runs. Street controls at nine selected times were closest to the scheduled frame in all nine cases when compared with immediate neighbours. The first draw differed by **12.19 RGB codes** on average. The eight later checks differed by 0.26–0.50 out of 255. The retained game runs use streaming and temporal history. The tests do not isolate the cause of the larger initial variation. The first frame is unsuitable for attributing small changes to a rendering feature. The largest change between adjacent film frames occurred at the planned cut, frame 720.

Bridge also matched all nine timestamps more closely than either adjacent frame. Its opening draw varied by 5.73 codes across runs, dropping to 0.23–0.58 on the eight other samples. The largest adjacent change was the cut at frame 600. Both 20-second films have 1,200 distinct raw images from each backend.

## Reproduction

Prepare the [packaged routes](sequences.md) and [browser films](film.md). Place the browser results under `$RUN/Schwartz/{street,bridge}/`. Use the screenshot stamps listed below during a **separate** verification run. Make a directory for each route under `$RUN/controls` with those PNGs named by simulation frame, such as `0.png` and `431.png`. Keep original screenshots outside the recording directory.

| Route | Tick numbers |
| --- | --- |
| Street | 0, 430, 431, 510, 718, 719, 720, 721, 1199 |
| Bridge | 0, 598, 599, 600, 601, 733, 734, 810, 1199 |

```sh
P=benchmarks/Parity
for name in street bridge
do
  python3 "$P/film_sequence.py" --work "$WORK" --engine "$UE_ROOT/Engine" \
    --route "$name" --label "full-$name" --reference "$RUN/controls/$name" \
    --out "$RUN/Unreal/$name"
  python3 "$P/pair_films.py" --root "$RUN" --out "$RUN/films" \
    --route "$name" --report "$RUN/$name-film.json"
done
```

The recorder uses a fresh linked stage and log label per invocation. It hashes every original RGB frame, compares control frames, and streams PNGs to FFmpeg. It consumes only temporary screenshots from that private run. An interrupted recording needs a fresh output directory and label. Keep the 1080p masters and the per-frame hashes locally.
