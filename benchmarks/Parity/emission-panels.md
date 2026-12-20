# Emission and base colour

The [surface test](../../tests/surfaces_gpu.mjs) renders one baked panel and one movable panel with warm base colours and a blue emissive texture. A control frame switches emission off. At 384 × 224 on WebGPU SwiftShader, the [paired report](emission-panels.json) measures the stationary panels against that control.

| Panel | Visible pixels | Base RGB MAE before | Base RGB MAE after | Lit blue increase after |
|---|---:|---:|---:|---:|
| Baked | 13,578 | 133.33 | 0 | 186.58 |
| Movable | 11,466 | 125.00 | 0 | 148.83 |

Values are 8-bit codes. The blue increase compares the candidate display with its emission-off frame. The movable panel shifts 12 cm to the right, then stops. Motion records and baked irradiance remain unchanged between builds. This fixture tests material storage and motion, with no claim about full-scene lighting or frame rate.

## Reproduce

Use the [surface test prerequisites](../../docs/surfaces_gpu.md#reproduce-the-checks), Python with NumPy and Pillow, and Node.js 24. Build each SDK from its own checkout with the same options. The baseline uses revision `2e22275`. Set `SDK` to a different absolute destination each time.

```sh
python3 build.py --compact --sdk-only --sdk "$SDK" \
  --modules levels,canopy,instancing,shadow_pages,upscale,indirect,reflections,visibility_buffer
```

Run the candidate fixture with both SDKs. The second command rechecks the saved PNGs offline.

```sh
python3 benchmarks/Parity/capture_panels.py --before "$OLD_SDK" --after "$NEW_SDK" --out dist/panels
python3 benchmarks/Parity/capture_panels.py --out dist/panels
python3 benchmarks/Parity/test_capture_panels.py
```

The two SDKs run sequentially in one browser. Each directory contains `capture.json` and 20 RGBA PNGs. Compare `noEmission-base.png`, `stationary-base.png` and `stationary-display.png`. Alpha in the identity and irradiance planes holds data. The verifier checks image hashes, shared fixture inputs, coverage, material channels and motion labels.
