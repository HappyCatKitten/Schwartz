# Lower Sector still-image baseline

[Measured output](still-errors.json) · [Capture settings](packaged.json) · [Surface diagnostics](buffers.md) · [Source scene and exposure](lower-inputs.json)

The standalone UE High and Schwartz Full WebGPU frames disagree most around the **left windows on Street** and **upper-right windows on Bridge**. In the first location Schwartz is darker, in the second it is brighter. Check the two facades under the same sky, reflection and exposure settings before applying any overall grade.

| Full 1920 × 1080 frames | Street | Bridge |
| --- | ---: | ---: |
| Mean absolute RGB error, 0–255 codes | 23.16 | 23.13 |
| Median / 95th percentile per-pixel RGB error | 17.67 / 59.00 | 18.67 / 56.33 |
| RGB root mean square error | 32.22 | 31.16 |
| RGB PSNR | 17.97 dB | 18.26 dB |
| Signed mean R, G, B, Schwartz minus UE | +13.20, +3.70, −0.23 | +17.23, +11.60, +5.22 |
| Squared difference retained by 8 × 8 block means | 81.75% | 80.59% |
| Share of absolute error on depth-aligned surfaces | 95.16% | 99.96% |

## Where to look

The table ranks the two largest mean RGB differences in each view on a fixed 16 × 9 grid of 120-pixel squares. Coordinates give the top-left corner, starting at zero. Actor and material labels identify the most visible surface within the tile in a **separate unjittered** Schwartz capture. A mixed tile can include several objects.

| View | Corner x, y | Mean error | Signed luma change | Dominant actor | Material |
| --- | --- | ---: | ---: | --- | --- |
| Street | 360, 360 | 71.55 | −71.98 | Building01_102 | M_SkyTower |
| Street | 360, 240 | 67.35 | −66.71 | Building01_103 | M_SkyTower |
| Bridge | 1680, 120 | 58.02 | +51.95 | Building01_42 | M_Apartment01 |
| Bridge | 1320, 960 | 50.46 | +48.57 | Building01_12 | M_SideWalk |

The wider M_SkyTower footprint contributes 17.90% of Street absolute RGB difference. The M_Apartment01 footprint contributes 46.54% on Bridge. These totals include shadows, reflections, texture response, decals, exposure and effects over those surfaces. The material itself may account for only a portion. The JSON also includes hand-picked inspection rectangles. Those use half-open pixel bounds and belong to this development scene.

## Separate the causes

1. **Scene and conversion.** The player-start object, replacement sky, glass fallback, decals and emissive packing can all affect the result. Depth misses cover only 0.31% and 0.04% of aggregate absolute RGB difference. Both-sky accounts for a further 4.53% on Street. The sky can still influence illumination and reflections everywhere. The [coverage test](lower-comparison-static.json) uses the editor's diagnostic pass. Its masks describe approximate regions on these temporal game frames, especially around silhouettes. Every pixel remains in the full score.
2. **Rendering.** On Street the selected blue window rectangle is 80.40 luma codes darker in Schwartz, while the right light bars are 25.24 codes brighter. On Bridge the upper-right windows are 56.93 codes brighter and the centre panels are 14.69 darker. These spatially coherent differences warrant separate lighting, reflection, shadow and post-process controls. One pair of final frames cannot identify a particular faulty pass.
3. **Repeat variation.** The Schwartz zero-time reset produced identical RGBA hashes on both views. This controls a fixed temporal phase. Animation noise and independent process variation are still open. A matching second packaged UE run was unavailable for this baseline. Null repeat entries mean unmeasured. The remainder after subtracting block means includes edges, textures and sampling differences and cannot be labelled noise.
4. **Colour and presentation.** RGB codes are measured directly on lossless pre-presentation frames. The first luma percentile changes from 9.52 to 19.16 on Street and 3.08 to 16.16 on Bridge. Both inputs are untagged full-range opaque 8-bit PNGs. The optional mean display luminance in the report assumes the standard sRGB transfer and cannot calibrate scene exposure or monitor output. No automatic gain, gamma correction, resampling, registration or image matching is applied. These captures cannot measure compositor, display or frame-delivery costs. Keep [runtime traces](ue_csv.md) and [browser timings](route.md) separate.

## Reproduce

Use Python 3, NumPy and Pillow. Provide `UE Street.png`, `Schwartz Street.png`, `UE Bridge.png` and `Schwartz Bridge.png` in one input folder. The basic command needs only those four PNGs. The additional options below use the original [WebGPU readbacks and comparison previews](buffers.md), the original cooked actor table and a separate output directory. Set `--static-report` if comparing a later build. Keep each run with its own manifests.

```sh
P=benchmarks/Parity
python3 "$P/still_errors.py" "$IMAGES" --buffers "$SC" \
    --actors "$LOWER_WORKSPACE/cooked/actors.json" --heatmaps "$WORK/heatmaps" \
    > "$WORK/still-errors.json"
python3 -m unittest discover -s "$P" -p test_still_errors.py
```

Add `--repeat "$OTHER"` for any independently captured files using the same names, camera, sample phase, settings, warm-up and clock. Each repeat compares to **its own runtime** with the later frame minus the first. Keep captures with changed configuration or a different anti-aliasing path in a distinct experiment.

The two local error maps per view use fixed scales recorded in the JSON. RGB error uses the mean absolute channel difference per pixel. Dark, cyan, yellow, red and white indicate 0, 24, 48, 96 and 255 codes respectively. Signed luma uses 0.2126 R + 0.7152 G + 0.0722 B on display codes. Blue indicates darker Schwartz pixels, orange brighter. The block statistic divides the mean squared 8 × 8 RGB block differences by full RGB mean squared error. The report uses null for undefined PSNR and block fractions on identical frames. Only numeric summaries and digests belong in source control.
