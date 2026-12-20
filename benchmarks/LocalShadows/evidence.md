# Measuring soft shadows

Both builds use the same camera, geometry and lighting. The previous
renderer shadows panels. Enabling `local_shadows` adds point and spot
shadows and changes the panel penumbra filter. The point and spot pairs
show the new silhouettes most clearly. The panel pair illustrates less
noise along the soft edge.

At 1280 × 720, a blocker moved laterally and away from the receiver
under a 1.06 m wide light. Seven HDR visibility profiles tested the
right shadow edge against a uniform-emitter projection. The expected
10–90% transition was 83–666 mm wide. Each profile retained one
connected dark interval at the 50% threshold.

| Hardware | Mean absolute width error before | After | Worst error before | After |
| --- | ---: | ---: | ---: | ---: |
| WebGPU, AMD RDNA 2 | 5.11 mm | 1.91 mm | 9.12 mm | 6.83 mm |
| WebGL 2, ANGLE on the same AMD GPU | 5.11 mm | 1.90 mm | 9.12 mm | 6.83 mm |

The screen sample spacing is 7.66 mm on this wall. Edge crossings are
interpolated. These errors describe this calibration and sampler, not
physical precision or frame time. At the nearest pose the previous
filter was more accurate (1.50 vs 6.83 mm). The means cover all poses.
Only the rising edge right of the darkest sample is used. The recorded
profiles quantize visibility to 0.001. Their largest downward step on
this edge fell from 0.024 to none at recorded precision. The raw
`maxReversal` field includes the opposite edge and is deliberately
excluded from this statistic.

All six cube axes, an oblique seam, a spotlight rotated 45°, a cone
exclusion and a per-light shadow disable control passed. Nine eligible
lights requested 19 pages alongside 32 unshadowed fills. The WebGPU grid
retained all 41 lights. Both backends respected ten assigned-page limits
from zero through sixteen. A complete point requires six pages. Each
spot or panel needs one. Every stationary second frame refreshed zero
pages. The backing texture rounds up to four-wide rows. The controller
limits assigned pages and exposes padding separately.

**Three paired repetitions per backend** used 12 fresh Chromium processes.
The three reports were byte-identical. All 36 PNG hashes
and both SDK hashes were verified. The goal is
correctness and repeatability. No timing or Unreal comparison is implied.

With WebGPU, tiled lights and bloom present in both small builds, Wasm
went from 133,970 to 139,243 bytes. The local shadows module added 5,273
bytes in this configuration. The compressed SDK went from 157,624 to
162,976 bytes.

## Repeat the check

The [summary](summary.json) gives the measured widths and the [raw profiles](motion.json) preserve the underlying samples. Use the same hardware, browser and SDK for each run. The [build procedure](README.md) explains how to set up the browser.

```bash
F=dist/local
bash benchmarks/LocalShadows/build.sh "$F/site"
for n in 1 2 3; do
    node benchmarks/LocalShadows/motion.mjs --hardware --webgl --site "$F/site" --out "$F/trial$n"
done
python3 benchmarks/LocalShadows/verify.py "$F/site" "$F"/trial{1,2,3}
```

This checks that the two SDKs, the twelve photos in each run, the pose sequence and the output profiles agree across the three trials on the test machine. Another machine can produce different image hashes.
