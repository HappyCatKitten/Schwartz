# Separating base colour from emission

[Street close-up](https://happycatkitten.github.io/Schwartz/#upgrades/21) · [Bridge close-up](https://happycatkitten.github.io/Schwartz/#upgrades/21/2) · [Independent test panels](emission-panels.md) · [Full measures](emission.json)

The browser used to mix an emissive texture into an opaque surface’s base colour. An illuminated sign could turn the underlying paint cyan even before the lighting pass. The WebGPU and GLSL material paths now preserve separate values where storage permits. The change works on the shared material representation. It has no special condition for this scene, mesh, camera or texture.

| Unjittered full-frame measure | Street before | Street after | Bridge before | Bridge after |
| --- | ---: | ---: | ---: | ---: |
| Mean absolute linear RGB error at agreeing depths | 0.004523 | 0.003593 | 0.004298 | 0.003746 |
| Pixels with error of at least 0.1 | 5,801 | 1,910 | 3,626 | 1,546 |

Errors compare the **material buffer** to the same original UE diagnostics. The same [depth rule](buffers.md) applies before and after. The [checker](emission_check.py) refuses changes in depth, packed normals, roughness, metallic, AO, actor identity or glow strength. It ranks the affected objects by changed pixel count. These results do not describe the percentage improvement in the final display.

The independent test uses two warm-coloured panels and an emission-off control. Both the stationary baked panel and the unbaked actor retain their original texture colour when a blue source turns on. The movable panel starts, moves and stops, exercising the motion metadata. See the [measurements](emission-panels.json) for the exact byte counts. The [finished Street image](https://happycatkitten.github.io/Schwartz/#upgrades/21/4) changes only slightly.

## Limits

Unbaked surfaces without canopy transmission have space to store emitter colour directly. Ordinary static surfaces with baked light use a 60-colour approximation. Motion, foliage and over-capacity markers keep priority. Surfaces needing those markers and the lighting attachment at once use the previous fallback. This does not add a render pass or an attachment. It does add shader arithmetic. No frame-rate gain is inferred. See [the channel layout](../../docs/surfaces.md#colour-and-detail).

## Reproduce

Use the original player at the [baseline Pages revision](https://github.com/HappyCatKitten/Schwartz/tree/afa49f926445b4e8b550c7c414b8a9e2d0195804/scenes/lower-sector) and a fresh candidate [player build](../../examples/showcase/REBUILD.md). Keep the same cooked map, textures and cameras. Point `EXR` to the unjittered buffer directory from the [editor diagnostics](ue-buffers.md). Both image sets use final frame 32 without TAA. The comparison slider uses identical 480 × 270 crops at (661,498) and (905,411) from unscaled 1080p data. The separate panel preview removes four edge rows at top and bottom for the 16∶9 slider.

```sh
P=benchmarks/Parity
node "$P/capture_lower.mjs" --site "$BEFORE" --out "$RUN/before" --stable --repeat
node "$P/capture_lower.mjs" --site "$AFTER" --out "$RUN/after" --stable --repeat
python3 "$P/emission_check.py" --before "$RUN/before" --after "$RUN/after" \
    --actors "$LOWER_WORKSPACE/cooked/actors.json" --inputs "$P/lower-inputs.json" \
    --ue "$EXR" --previews "$RUN/previews" > "$RUN/emission.json"
node tests/showcase/backends.mjs --site "$AFTER" --width 768 --batches 1 --frames 4 --shots 0,1
```

On the AMD host the two moving WebGL 2 and WebGPU views differed by 0.091 and 0.038 of 255 on average. [Backend results](emission-backends.json) cover only these shots. The separate [panel test](emission-panels.md) exercises the synthetic cutout fixture.
