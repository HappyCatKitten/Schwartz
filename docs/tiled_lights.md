# Tiled direct lights

A small inspection lamp can disappear when a distant row of brighter fixtures pushes it out of the camera's top 32. The optional `tiled_lights` module tests each light against screen tiles before that ranking can drop it. Enable the module for a WebGPU game and opt in on the renderer.

```sh
python3 build.py --modules tiled_lights --compact --sdk-only --sdk build/tunnel.mjs
```

```js
const active = engine.setTiledLights(true);
if (active) {
    engine.setLightProfile(lampID, {
        falloff: 3,
        candela: [870, 690, 315, 73, 10, 0, 0]
    });
}
engine.draw(0);
console.log(engine.tiledLightStats());
```

The feature pulls in `webgpu` and `spotlights`. The current renderer starts in ranked mode. `setTiledLights(false)` restores that path and releases the expanded GPU buffer on the next draw. WebGL 2 returns false from the enable request and keeps the original fixed masks. Profiles apply only when the expanded grid is active. The module adds no storage bindings or Wasm imports when omitted.

## Shape and placement

The actor still controls colour, peak power and range. The profile samples describe an axially symmetric luminous intensity distribution. Supply 2 to 181 finite non-negative candela samples at equal vertical angles from 0 to 180 degrees, including both endpoints. The renderer divides by the positive peak and interpolates in angle around the actor's local −Z axis. A flat positive curve preserves intensity. A spot cone or panel aperture further narrows the beam. These relative curves support measured axial slices and authored shapes. Loading a full IES file, horizontal asymmetry and calibration in absolute lumens are outside this module.

For solid surfaces and glass, the range window is `max(0, 1 - (distance/range)^4)^falloff`. The softened inverse-square term is unchanged. Choose `falloff` between 0.25 and 8. The default 2 reproduces the existing edge. Rain preserves its quadratic radial input to this exponent. Omit the candela list to adjust the edge alone.

```js
engine.setLightProfile(lampID, {falloff: 5});
engine.setLightProfile(lampID, null);                      // clear one profile
engine.setLightProfile(localID, {candela: [40, 15, 0]}, cellID);
```

A profile uses a scene-local actor ID and an optional zero-based partition cell ID. Separate scopes keep identical IDs in different cells independent. Settings survive camera motion and cell eviction. Clear them when reusing an actor ID for a different object. Loading a new scene clears the table. The table accepts up to 4,096 overrides. An invalid update leaves the previous profile intact.

## Cost and scope

The CPU clips every enabled emitter's attenuation sphere to two 16 × 8 grids, one for the main camera and one for the active planar reflection. Both use the jittered projection. No scene-wide selection score gates this step. Sparse tiles contain source indices. Beyond 32 intersections, a tile switches to a multiword bit set when that saves space. A crowded tile in a sparsely populated view can retain an explicit list of any length. This keeps the GPU from scanning a large mostly empty mask. Every surviving source still gets an exact range test and the material's ordinary direct-light evaluation.

One WebGPU binding carries the headers, emitter records, light profiles and tile payloads. Each source record uses 80 bytes, or 112 with rectangular emitters. Binding growth invalidates cached frame-graph groups. A binding larger than the device limit falls back to the ranked path for the whole frame. Inspect `active` and `reason` after drawing. `sources` counts all enabled emitters, `assignments` counts tile intersections across both grids, `peak` is the maximum tile load and `overflowTiles` counts tiles with over 32 sources. `indexWords`, `uploadBytes` and `capacityBytes` distinguish the index payload, full upload and allocated storage.

This expands primary and reflected direct lighting, forward glass highlights and light on rain particles. The separate mist approximation, indirect surface-card injection and existing shadow atlas retain their own selection budgets. No new shadow slot is guaranteed. Pathological views with many overlapping, full-screen lamps can be expensive because each covered pixel evaluates those lamps.

## Reproduce the comparison

Use the [browser test environment](../tests/showcase/README.md). Omit `--movie` to skip FFmpeg. Omit `--hardware` to use the software test backend.

```sh
cargo test --lib --features tiled_lights,rect_lights,partition,water,surfaces,material_layers,render_graph,transmission
node tests/tiled_light_host.mjs
node tests/tiled_lights.mjs --hardware --hd --save build/tunnel --movie
```

The [fixture](../tests/showcase/light_tunnel.mjs) measures the cyan lamp by drawing the same view twice and setting only its colour to black for the second draw. Its power, reach, geometry and ranking stay fixed. A pixel counts when the blue channel changes by more than 0.01 in linear HDR, before reflections and grading. Temporal AA is off during measurement.

[Recorded WebGPU run](../benchmarks/Lighting/tunnel.json) on AMD RDNA 2 at 1280 × 720, quality 2, with 1,651 actors and 249 sources

| Test | Ranked | Tiled |
| --- | ---: | ---: |
| Drive poses with a missing cyan lamp | 4 of 9 | 0 of 9 |
| Contributing pixels before a stronger fixture enters a fixed view | 34,087 | 34,087 |
| Contributing pixels after it enters | 0 | 34,087 |

The busiest tile on the drive contained 70 sources. At camera Z = 7 the expanded path uploaded 38,368 bytes and 17 tiles exceeded 32 lights. Reversing the route and cutting to the far end preserved the repeated samples. A separate 69-source check sums four ranked batches of at most 18 sources each after subtracting their shared baseline. Relative absolute RGB error was 0.00243% against the tiled pass, with nine clipped components excluded. A flat profile reproduced the original value. The nine-sample beam reduced the affected pixels from 104,825 to 22,082. Restoring the default returned to 104,825.

The optional gallery images use 12 matching temporal samples per side. The [four-second reel](../tests/showcase/tunnel_reel.mjs) runs independent temporal histories, an overhead travelling strip and a second red probe near the end. Each frame pairs the ranked view on the left with the tiled view on the right. FFmpeg encodes 240 rendered pairs at 60 Hz. Playback cadence does not measure live frame rate.
