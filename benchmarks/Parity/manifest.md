# Freeze the rendering comparison

[Measured input manifest](lower-sector.json) · [Player](https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/1/day) · [Original map and archive](../../examples/showcase/export/lower/README.md)

## Two different observations

The existing Unreal reference images come from an UnrealEditor Development game-mode run. That log reports UE 5.9.0 CL 61469031, the original MA_Mod03 map, Vulkan SM6, Mesa 26.0.8 on AMD Rembrandt, all 11 scalability groups at Epic, a 25 fps cap and texture streaming disabled. Hardware tracing was switched off. The driver also reported a ray-tracing restriction. The log shows Lumen and virtual shadow settings, but leaves actual per-mesh Nanite use and the rendered passes unverified.

An independent browser check loaded the [published scene](https://github.com/HappyCatKitten/Schwartz/tree/71178c751b223da49686722e105612d8d1b1028e/scenes/lower-sector) locally in headless Brave. It sampled the start of the Full tour eight times at a fixed clock on each backend. Both WebGPU and WebGL 2 reported 1920 × 1080 internal and output dimensions, temporal antialiasing and 212,171 surface cards. Both produced a non-uniform readback. The trial reported no extra diffuse transfers, cached ray hits or resident virtual shadow pages at this instant. WebGPU identified the AMD architecture and WebGL 2 exposed the Vulkan adapter name. The flags explicitly request hardware Vulkan and enable WebGPU, so availability in an unmodified browser still needs separate checks.

These runs cover different views and workloads. Neither a frame-time ratio nor a visual parity score follows from them.

## Reference contract

The manifest separates the **target**, **explicit project configuration**, **last reported settings** and **rendered evidence**. For the first packaged comparison the target is UE 5.9.0 High with software Lumen, Nanite on eligible geometry, virtual shadows and TSR at 100% input scale, against a Full Schwartz WebGPU build at the same input and output size. The WebGL 2 check records fallback coverage. The numeric quality scales differ between engines.

The audit shows departures under `targetDifferences`. The `different` table lists observed values, and `unreported` lists omitted settings. Runtime queries are distinguished from startup assignments. A null result is unknown. A cook can select a target without submitting a frame. Check pass counters, camera and motion alignment, per-mesh eligibility and the actual device before timing. Use the same texture streaming policy in a timed comparison.

## Repeat the audit

Run from the Schwartz repository with Python 3.10+ on Linux. Loading the optional browser scene requires Node 20+, Playwright, a trusted [locally built tour](../../examples/showcase/REBUILD.md), and a compatible Chromium browser. Supply only the served scene directory containing index.html, sizes.json and chunks. Set `SCHWARTZ_PLAYWRIGHT` to an absolute path to the Playwright entry point and `CHROME_BIN` to the browser executable if needed.

```sh
python3 -m unittest discover -s benchmarks/Parity -p test_manifest.py
python3 benchmarks/Parity/manifest.py \
    --engine "$UE_ROOT/Engine" \
    --project "$WORK/SectorRef/SectorRef.uproject" \
    --archive "$SOURCE/LowerSector.zip" \
    --cook-log "$WORK/logs/cook.stdout" --log "$WORK/logs/smoke.stdout" \
    --site "$SITE/scenes/lower-sector" --probe \
    --revision "$BUILD_COMMIT" --pages-revision "$PAGES_COMMIT" > run.json
```

Use the **uncooked** staged project as the source for hashing. Pass a standalone UnrealGame log as `--log`, or an existing editor diagnostic for the historical check. The `--cook-log` report is optional and kept separate. The script never launches Unreal. Omit `--probe` to skip browser execution. Omitting `--site` skips the player inventory too. Git revisions are optional full commit IDs supplied by the operator. File digests identify the actual inputs.

The source inventory covers UE packages below Content/LS_Mod. The site digest covers all hosted tiers and ignores HTTP compression. Both combine sorted relative path names and the file content hashes, so moving a directory leaves its digest unchanged. Each addressed binary chunk is checked against its own name. Anomalies in a requested browser probe yield exit code 2 **after** writing the report. Historical differences in the Unreal log are recorded without failing the audit.
