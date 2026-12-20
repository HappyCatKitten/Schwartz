# Lower Sector colour controls

[Code values and transfer tests](colour-check.json) · [Unmodified stills](still-errors.md) · [Camera timing](motion.md)

The brightness difference changes with the view. A single gain measured at Street frame 510 would lower the RGB error there from 26.54 to 21.97 codes, but would raise the original Street still from 23.16 to 24.50 (+5.8%) and Bridge frame 0 from 23.88 to 25.20 (+5.5%). **All reported baseline pixels remain untouched.** These estimates use joint code counts.

| Pair | Original RGB error | Median light difference, stops | Median R / G / B differences, stops |
| --- | ---: | ---: | ---: |
| Street still | 23.16 | +0.171 | +0.270 / +0.192 / +0.046 |
| Bridge still | 23.13 | +0.387 | +0.433 / +0.423 / +0.095 |
| Street 0 | 26.39 | +0.047 | +0.267 / +0.038 / −0.093 |
| Street 430 | 28.53 | +0.943 | +1.227 / +0.997 / +0.566 |
| Street 431 | 29.79 | +0.786 | +1.048 / +0.808 / +0.506 |
| Street 510 | 26.54 | +0.536 | +0.528 / +0.518 / +0.570 |
| Street 1199 | 25.36 | +0.650 | +0.669 / +0.691 / +0.426 |
| Bridge 0 | 23.88 | +0.180 | +0.384 / +0.230 / −0.195 |
| Bridge 733 | 23.45 | +0.425 | +0.270 / +0.470 / +0.420 |
| Bridge 734 | 24.53 | +0.281 | +0.149 / +0.287 / +0.301 |
| Bridge 1199 | 18.92 | +0.406 | +0.592 / +0.447 / +0.181 |

Positive values mean brighter Schwartz display signals. Street 430 to 431 shifts by −0.157 stops and Bridge 733 to 734 by −0.144 across lamp switches. Content, adaptation, shading and post-processing can all change the reading. Separate still and motion runs differ in scene setup and temporal history. The data cannot isolate a camera exposure setting.

## Calibration limits

* **Code range.** The inputs are full-range, opaque RGB8 or RGBA8 PNGs. In both original stills, about 5.41% of UE pixels and no Schwartz pixels have a channel at zero. At Street 510 the shares are 10.33% and 0%. A channel reaches 255 in 0.67% and 0.85% respectively there. The report separates per-channel, any-channel and all-channel endpoints. These indicate possible clipping. Deliberate colours can also reach the bounds.
* **Transfer.** Assume standard sRGB for both untagged captures. Normalise each code to `c = code / 255`. Decode with `c / 12.92` up to 0.04045, otherwise `((c + 0.055) / 1.055)^2.4`. All 256 codes round-trip, 18% linear grey encodes to 118, and code 128 decodes to 0.21586. The report includes both samples around the transfer breakpoint.
* **Meter.** Average linear RGB in fixed 8 × 8 blocks. Use Y weights 0.2126, 0.7152 and 0.0722. Take the median of `log2(Schwartz / UE)` where both Y values lie between decoded codes 16 and 239 inclusive. Per-channel meters also require that channel inside the same range. Retain all pixels in raw error and endpoint counts. The JSON reports sample support and the 10th and 90th percentiles.
* **Check a fixed gain elsewhere.** The tool holds the inverse median light gain or three inverse channel gains from one anchor constant across every pair. It predicts 8-bit error, worsened channel counts and new endpoint hits from the 256 × 256 joint histogram per channel. The smaller −0.171 stop Street-still gain lowers mean error across all eleven samples, yet worsens 39.5% of its own channel values. Inspect [local errors](still-errors.md) before adjusting a renderer. The tests never export altered proof frames.
* **Display.** These are pre-presentation values. No chart under controlled illumination, colorimeter, ICC measurement, OS compositor or monitor response was captured. Physical white point, primaries, black level, peak luminance and HDR output remain unverified.

## Repeat the measurement

Use NumPy and Pillow. Provide the original [stills](still-errors.md) and [browser frames](route.md). The route indices below use the logged screenshot command event minus 90, one event before the UE camera cache query. The filenames apply only to this capture. Confirm the command log and capture order after any rerun. Omit cut-adjacent samples here to keep temporal reset behaviour separate. The script checks the browser replay hashes and both still hashes. Use `--pin` to verify every original moving UE file and reject missing pairs.

```sh
P=benchmarks/Parity
python3 "$P/colour_check.py" "$IMAGES" --browser "$BROWSER_RUN" \
    --pair street 0    "$UE_SHOTS/ScreenShot00005.png" \
    --pair street 430  "$UE_SHOTS/ScreenShot00006.png" \
    --pair street 431  "$UE_SHOTS/ScreenShot00007.png" \
    --pair street 510  "$UE_SHOTS/ScreenShot00008.png" \
    --pair street 1199 "$UE_SHOTS/ScreenShot00013.png" \
    --pair bridge 0    "$UE_SHOTS/ScreenShot00014.png" \
    --pair bridge 733  "$UE_SHOTS/ScreenShot00019.png" \
    --pair bridge 734  "$UE_SHOTS/ScreenShot00020.png" \
    --pair bridge 1199 "$UE_SHOTS/ScreenShot00022.png" \
    --pin "$P/colour-check.json" > "$WORK/colour-replay.json"
python3 -m unittest discover -s "$P" -p test_colour_check.py
```
