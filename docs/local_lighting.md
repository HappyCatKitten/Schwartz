# Moving reflections, contact shadows and surface detail

The [Nightshift](nightshift.md) example opts into four independent renderer extensions. All four are off in the default library. Each works with the Linux GL and browser WebGL 2 backends. See [weather](weather.md) for the controls that drive droplets.

## Directional lamps

The default renderer ranks local lights by power, range and camera distance. Only the top 32 reach its tile masks. For dense WebGPU scenes, [tiled direct lighting](tiled_lights.md) assigns all overlapping sources before this cutoff. To protect a dim but important accent near the viewer, set `scene::PRIORITY_LIGHT` (128). Its extra selection weight goes to zero at 32 m. This has no effect on a selected light's radiance.

With the optional `spotlights` feature, add `scene::SPOT_LIGHT` (256) to a `POINT` actor. The cone faces local −Z. Set `size.x` to the outer half angle in degrees (1–89) and `range` to its reach in metres. The cone softens towards its edge on solid surfaces and on rain, and mist integrates three samples of this falloff. The default point lights remain omnidirectional. Each light adds a four-float direction and cutoff to the frame uniforms in this build. The feature adds no shadow maps, so light can leak through an occluder.

## Lights added after a bake

An imported surface with a complete local irradiance map already includes diffuse light from its original fixtures. Those lights continue to supply highlights. For a moving or newly spawned light absent from the bake, set `scene::UNBAKED_LIGHT` (2048) on its `POINT` actor to restore its live diffuse term on these receivers. Point, spot and rectangular lights all support the flag.

```js
const light = engine.createActor(15, [0, 3, 0])
light[2] |= 2048
light[17] = 12
light[27] = 6
engine.addActor(light)
engine.updateActors()
```

The flag uses the spare fourth component of each light’s power. It leaves highlights, shadow selection, indirect estimates and receivers without a local bake unchanged. Keep it clear on lights already included in the atlas. Moving one of those lights still requires removing the old illumination from the bake. Run `node tests/unbaked_lights.mjs` with Playwright for a mixed-fixture test on WebGPU and WebGL 2. Add `--hardware` for a native adapter or `--point-only` for a build without directional emitters.

## Rectangular emitters

Select `rect_lights` for one-sided light panels with contact-hardening shadows in WebGL 2, WebGPU and desktop OpenGL. [Compare the light on the cargo bot](https://happycatkitten.github.io/Schwartz/#upgrades/3). In [daylight](https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/2/day), press **R** to compare the nine original panels with the spotlight fallback or turn off just their shadows. The night tour keeps its baked diffuse light and uses live highlights on those surfaces.

Use the [actor helper](actors.md) or set `scene::RECT_LIGHT` (512) on a `POINT` actor. The source emits along local −Z. Give the panel its full width and height in metres through `size.x` and `size.y`. Roll rotates the panel, highlight and shadow filter together. `NO_SHADOW` opts out of local depth rendering. `range` cuts off illumination around the centre of the panel.

* The diffuse integral uses the solid angle of the clipped rectangle. A linearly transformed cosine approximates the GGX highlight. The radiance grid separately checks four points on each source for indirect light.
* Up to 16 of the 32 visible light candidates get a tile in a 4 × 4 depth atlas. Tile widths are 128, 256, 384 and 512 texels at quality levels 0 through 3. Other panels still emit. Static tiles survive camera motion and changes in light power. Moving casters refresh their affected views.
* Each shadowed panel estimates blocker distance, then filters the depth comparisons over a footprint determined by the two source dimensions. A single projection from the light centre covers about 152° horizontally and vertically. Shadows fade outside that projection. Occluders visible only from the corners of a panel can be missed.

```js
engine.setRectLights(true, true); // finite lights and local shadows
engine.setRectLights(true, false); // same lights without shadow filtering
engine.setRectLights(false); // broad cone fallback
console.table(engine.lightingStats().panels);
```

Run `node tests/rect_lights_gpu.mjs` to validate the integrals and depth filtering. The [showcase checks](../tests/showcase/README.md) accept `--panels` for measurements of highlight shape, penumbra width and atlas reuse on an actual built SDK.

### Compare the browser backends

Add `webgpu` to a `rect_lights` build to use the [WGSL panel integrals and shadow filter](../web/gpu/rect_lights.wgsl). The [depth pass](../web/gpu/rect_depth.wgsl) writes one perspective tile per refreshed emitter. A scissored far-depth triangle clears each changed tile, preserving all other slots. The pass flips the vertical clip coordinate so row zero in the atlas matches the sampler and the WebGL projection. Empty tiles clear even when there are no casters.

Run `node tests/local_lighting_webgpu.mjs` with the [browser test environment](../tests/showcase/README.md). Add `--hardware` to require a hardware adapter. The test compares WebGL 2 and WebGPU HDR lighting and composition, including a moving panel, a full atlas with 18 candidates, a single-tile refresh, a quality change, a back-facing emitter, the cone fallback, [reflection maps](reflections.md#local-hdr-reflection-maps) and a reflected emissive strip.

To use the actual Lower Sector geometry, add `--sector /path/to/lower-sector` pointing to an unpacked showcase scene with `index.html` and `chunks/`. The test rebuilds both renderers from this checkout and loads the compact night materials, local radiance data, surface cache and seven reflection maps. It disables weather and substitutes the scene's opaque pane meshes for transmissive glass to isolate the lighting passes.

On AMD Radeon Rembrandt at 576 × 324, quality 2, all nine imported shadow tiles refreshed on the first frame and none on the second. Across the two camera positions and four control frames, the mean absolute difference per RGB channel was 0.00033–0.00037 in lighting and 0.00037–0.00047 after composition. The test maps each linear channel `x` to `x / (0.18 + x)` before comparing. Silhouette and reflection edges can differ more than the frame mean.

## Reflections

Enable `probes` in WebGL 2, WebGPU or desktop OpenGL and mark the main actor with `scene::PROBE_ANCHOR` (flag 8). Mark other parts of the same assembly with `scene::PROBE_OMIT` (16). The nearest visible-in-scene anchor within 52 m of the camera wins, even outside the camera frustum. The centre comes from its transformed mesh bounds. This is one capture for local glossy surfaces. Contribution fades from 3 to 7 metres away from the anchor.

Each face has a separate visibility query and depth test. The capture uses six views in a 3 × 2 atlas. Face widths are 96, 144, 224 or 320 texels across the four quality levels. The outer two texels accommodate edge filtering. The renderer stores logarithmic RGB and radial hit distance in an RGBA8 target, with a separate depth attachment. Each face retains its own world-space eye to correct reflections under translation. The first draw and large jumps render all faces. A moving source refreshes at most one face per frame on lower settings, two on higher settings. A stationary source reuses all six. Call `renderer.probe.invalidate()` after an independent edit to static scenery. In the JS SDK `engine.setProbe(true)` also forces a fresh capture.

`engine.probeStats()` exposes `active`, `origin`, `side`, `faces` and `triangles`. Use `engine.setProbe(false)` to disable sampling and release the full atlas on the next draw. An unmarked scene only binds a 3 × 2 placeholder.

The capture uses nearby rigid geometry, vertex colours, emissive materials, direct sunlight and a sky term. Moving actors are excluded. It omits secondary reflections, local shadowing, fine material textures and distant buildings. Occlusion at object boundaries and layered glass are approximate. A moving probe can have seams between faces captured at different times. This is separate from the planar water reflection and the screen-space ray pass.

### Moving probe validation

The [WebGPU face pass](../web/gpu/probe_scene.wgsl) redraws only the requested directions. The [reflection filter](../web/gpu/probe.wgsl) uses each face’s recorded origin, so a partially refreshed atlas can combine views captured from different positions. A local HDR map, when enabled, blends over the moving probe according to the map’s spatial and roughness coverage. The screen-space reflection pass uses that same environment when replacing a hit.

Run `node tests/probe_webgpu.mjs --hardware` to compare the live probe on WebGPU and WebGL 2. Omit `--hardware` to use SwiftShader. The test surrounds a polished sphere with six contrasting emissive panels and checks their orientation, radial depth, reflection strength, exclusion flags, atlas reuse and updates at every quality setting. It also checks that removing a panel clears stale color and depth.

## Contact shadows

Enable `contact_shadows`. Flag up to eight nearby actors with `scene::CONTACT_SHADOW` (32). `scene::ROLLER` (64) narrows the footprint for a wheel with an X axle. `NO_SHADOW` disables the contribution. The nearest eight marked actors within range are selected each frame. `engine.setContactShadows(false)` disables the effect.

The renderer estimates soft occlusion from projected oriented bounds, distance from the ground and the height of the receiver. This term follows the submitted physics or animation transforms. It is applied after the road film so a reflection cannot erase the contact patch. This approximation works best on flat ground. Complex concave shapes, articulated feet or moving surfaces can need several smaller volumes or real shadow maps.

## Coatings

Choose `mesh::Finish(tint, mesh::PAINT_STYLE)` (8) or `mesh::Finish(tint, mesh::GLAZING_STYLE)` (9) when authoring geometry. Without `coatings` these vertices still show the tinted base. The feature adds fine object-space detail and a surface-dependent roughness response. With `weather`, wetness and precipitation drive rain beads. Glazing is dark and reflective, with no view into a transparent cabin. A non-white glazing tint overrides the actor colour to support a mixed-material assembly.

## Verify

Create the game SDK from [the reproduction commands](nightshift.md#rebuild). In an ES module served from the repository root, call

```js
import {verifyNightshift} from "./tests/nightshift_web.mjs";
const result = await verifyNightshift(await import("./dist/night.mjs"));
console.log(result);
```

This tests the initial capture, reuse, partial updates, teleport, separate image changes with contact and probe switching, halfway through a weather transition, redirecting a transition, and returning to authored settings. Time-varying dithering can produce a nonzero control image difference. The test compares effects against a control pair from consecutive frames.
