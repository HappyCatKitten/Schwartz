# Lower Sector surface agreement

[Spectator control](lower-comparison-clean.json) · [Original unjittered EXRs](lower-comparison-static.json) · [TSR EXRs](lower-comparison.json) · [Schwartz temporal frames](schwartz-buffers.json) · [Schwartz stable frames](schwartz-stable.json)

These tests compare visible geometry and material inputs in the two [original views](lower-inputs.md) at 1920 × 1080. The reference is [UnrealEditor 5.9.0 in game mode](ue-buffers.md), High with textures resident. Schwartz uses the Full WebGPU daylight player. The [standalone UnrealGame comparison](README.md) covers final appearance. Similar depth or material values cannot establish similar lighting, motion quality or frame times.

## Follow-up with the spectator camera

The [player-body check](ue-spectator.json) changes only the way Unreal starts the local player. Its two new depth buffers differ from the originals exactly where the default player sphere was visible. All pixels still count. The original measurements below remain available.

| AA off on both sides | Street | Bridge |
| --- | ---: | ---: |
| Depth matches / visible union | 1,861,744 / 1,861,766 | 2,073,589 / 2,073,600 |
| Depth match rate | 99.99882% | 99.99947% |
| Remaining misses | 22 | 11 |

## Original findings

Both engines rendered the same two views with anti-aliasing off to remove temporal jitter. Each match requires geometry on both sides at the same pixel and radial error within the larger of 2 cm and 0.25% of UE distance. The denominator includes all pixels with geometry on either side. Both-sky pixels are counted separately. No image alignment, interpolation or search for neighbouring matches is applied.

| Unjittered observations | Street | Bridge |
| --- | ---: | ---: |
| Depth matches / visible union | 1,858,852 / 1,861,766 | 2,073,284 / 2,073,600 |
| Depth match rate | 99.8435% | 99.9848% |
| Median absolute distance error on shared geometry | 6.38 mm | 7.00 mm |
| Depth Pearson r on shared geometry | 0.999887 | 0.999993 |
| Median normal error on matching depth | 0.426° | 0.224° |
| 95th percentile normal error on matching depth | 8.215° | 3.664° |
| Mean absolute base RGB error, linear | 0.00452 | 0.00430 |
| Mean absolute roughness error | 0.01638 | 0.01217 |
| Mean absolute metallic error | 0.00567 | 0.00645 |

The last three rows also use matching depth. Both JSON reports include all shared geometry and depth-matched measurements separately, per-channel correlations and the largest outliers by visible Schwartz actor ID. These thresholds localise differences. They do not measure an overall percentage of visual quality.

* A runtime object near the UE player start explains most depth misses. A separate 40 cm sphere around `PlayerStart_0` contains 2,892 of the 2,914 misses on Street and 305 of 316 on Bridge. The test back-projects UE samples alone using the source camera matrix and radial depth. All these differences remain in the main results. Actor IDs such as PowerCart and Floor identify the surfaces behind the object in Schwartz.
* The largest base-colour outliers are on Building01_014 and Entrance01top. The captured [surface shader](../../web/gpu/surfaces.wgsl) mixes the emissive hue into stored albedo. It also adjusts roughness for normal variation and clamps it to at least 0.045. The floor accounts for 12,292 of the 17,177 Street roughness differences of 0.15 or greater on aligned surfaces.
* The temporal player displaces projected landmarks by about (+0.219, −0.281) pixels on draw 32. The stable cameras differ from the original landmarks by under 0.00034 pixels. Both temporal captures repeated with byte-identical output and G-buffers on the same adapter. Temporal phases vary between engines. The following table keeps all four combinations visible.

| UE | Schwartz | Street depth matches | Bridge depth matches |
| --- | --- | ---: | ---: |
| AA off | AA off | 99.84% | 99.98% |
| AA off | TAA | 93.03% | 98.43% |
| TSR | AA off | 96.72% | 97.33% |
| TSR | TAA | 88.11% | 98.16% |

## Reproduce

Use the trusted local [showcase build](../../examples/showcase/REBUILD.md), Linux Chromium with Vulkan hardware WebGPU, Node and Playwright, Python 3 with NumPy and Pillow, and FFmpeg and FFprobe with native `gbrapf16le` EXR support. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` to an alternate browser binary or Playwright module if needed. Set `SITE` to the Lower Sector player directory, `SC` to a new scratch directory and `LOWER_WORKSPACE` to the matching import workspace. The scripts use the repository root as the working directory.

```sh
P=benchmarks/Parity
node "$P/capture_lower.mjs" --site "$SITE" --out "$SC" --repeat
node "$P/capture_lower.mjs" --site "$SITE" --out "$SC/stable" --stable
python3 "$P/lower_buffers.py" "$SC" --previews "$SC" --metrics "$SC" > "$SC/schwartz-buffers.json"
python3 "$P/lower_buffers.py" "$SC/stable" > "$SC/schwartz-stable.json"
LOWER_BUFFERS="$SC" python3 "$P/test_lower_buffers.py"
```

Generate all three UE captures with the [diagnostic recipe](ue-buffers.md). Keep each run's JSON with its EXRs. The comparison checks the EXR digests against those reports. Omit `--actors` to report only numeric IDs.

```sh
EXR=SectorRef/Saved/Screenshots/LinuxEditor
ACTORS="$LOWER_WORKSPACE/cooked/actors.json"
python3 "$P/compare_buffers.py" "$SC" --actors "$ACTORS" \
    --ue "$WORK/clean/$EXR" --ue-report clean.json > "$SC/lower-comparison-clean.json"
python3 "$P/compare_buffers.py" "$SC" --actors "$ACTORS" \
    --ue "$WORK/stable/$EXR" --ue-report stable.json --previews "$SC/compare" \
    > "$SC/lower-comparison-static.json"
python3 "$P/compare_buffers.py" "$SC" --actors "$ACTORS" \
    --ue "$WORK/diag/$EXR" --ue-report diag.json > "$SC/lower-comparison.json"
```

## Readback and conversions

The capture reads the final WebGPU surface with [readFrame](../../tests/webgpu_web.mjs) immediately after 32 zero-time draws. A compute pass then loads the three RGBA8 attachments and samples depth24plus. The lossless PNG stores RGBA bytes before browser composition. The compressed planes contain consecutive top-left row-major arrays of base + AO, octahedral normal + roughness + metallic, actor metadata, then sampled float32 depth in little-endian order. SHA-256 covers raw bytes after decompression. The index hash identifies the entry page only.

* [Projection and normal decoding](../../web/gpu/frame.wgsl) use the captured frame constants. For pixel indices `x,y` and sampled depth `z`, multiply `[2(x+.5)/w−1, 1−2(y+.5)/h, 2z−1, 1]` by the captured inverse matrix, divide XYZ by W and subtract the eye. Vector length yields radial metres. The dot product with camera forward yields axial metres. Depth at or above 0.9999999 is sky. Optional `*-m.f32.gz` arrays use zero for that mask.
* Unfold the octahedral RG normal and normalise. Swapping Y and Z gives UE world axes. `normals_camera` additionally projects onto camera forward, right and up. UE uses `normalize(2 × RGB − 1)` and the exported radial distance is already in metres. A saturated half-float of 65504 marks the reference sky. FFmpeg decodes the native four planes without converting them to display range.
* Each normalised base byte `c` uses the shader's cubic `c × (c × (0.305306011 × c + 0.682171111) + 0.012522878)` before comparison with UE linear colour. Material maps use linear [0, 1] values. Angular error uses the clamped dot product in degrees. Pearson r uses each raw scalar or vector channel separately.
* Comparison previews use the same sRGB display encoding for both base colours, XYZ mapped to [0, 1] for both normals and `log(1 + metres) / log(101)` for both radial distances. Black means sky in both views on the coverage map. Dark blue indicates matching depth, yellow marks a shared-depth miss, red marks Schwartz-only geometry and cyan marks Unreal-only geometry. The white spawn mask is a separate diagnostic.
