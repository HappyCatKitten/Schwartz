# Moving reflections, contact shadows and surface detail

The [Nightshift](nightshift.md) example opts into three independent renderer extensions. All three are off in the default library. Each works with the Linux GL and browser WebGL 2 backends. See [weather](weather.md) for the controls that drive droplets.

## Reflections

Enable `probes` and mark the main actor with `scene::PROBE_ANCHOR` (flag 8). Mark other parts of the same assembly with `scene::PROBE_OMIT` (16). The nearest visible-in-scene anchor within 52 m of the camera wins, even outside the camera frustum. The centre comes from its transformed mesh bounds. This is one capture for local glossy surfaces. Contribution fades from 3 to 7 metres away from the anchor.

Each face has a separate visibility query and depth test. The capture uses six views in a 3 × 2 atlas. Face widths are 96, 144, 224 or 320 texels across the four quality levels. The outer two texels accommodate edge filtering. The renderer stores logarithmic RGB and radial hit distance in an RGBA8 target, with a separate depth attachment. Each face retains its own world-space eye to correct reflections under translation. The first draw and large jumps render all faces. A moving source refreshes at most one face per frame on lower settings, two on higher settings. A stationary source reuses all six. Call `renderer.probe.invalidate()` after an independent edit to static scenery. In the JS SDK `engine.setProbe(true)` also forces a fresh capture.

`engine.probeStats()` exposes `active`, `origin`, `side`, `faces` and `triangles`. Use `engine.setProbe(false)` to disable sampling and release the full atlas on the next draw. An unmarked scene only binds a 3 × 2 placeholder.

The capture uses nearby rigid geometry, vertex colours, emissive materials, direct sunlight and a sky term. Moving actors are excluded. It omits secondary reflections, local shadowing, fine material textures and distant buildings. Occlusion at object boundaries and layered glass are approximate. A moving probe can have seams between faces captured at different times. This is separate from the planar water reflection and the screen-space ray pass.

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
