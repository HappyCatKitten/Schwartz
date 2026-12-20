# Screen probes and off-camera reflections

A bright sign behind the camera can light the street and appear in a mirror. A depth buffer by itself cannot tell you where that sign is. Schwartz captures a compact description of nearby static surfaces, computes their outgoing light on the GPU and traces against that description when screen pixels are missing.

Try [Lightwell](https://happycatkitten.github.io/Schwartz/#demo/lightwell). Turn around to see the lights, change the lamp colour, then close the shutter. The two walls receive no direct illumination from the lamp. The [room checks](card_cook.md#lightwell-lighting-lab) measure both diffuse transfer and mirror reflections before tone mapping.

## Use it

Add `surface_cache` to the game. It enables `indirect` and `radiance`. Add `reflections` for the separate glossy pass. The [cooker](card_cook.md) writes `SCCARDS1` captures from a level and an optional material table. For a second projection at corners or on the back of a wall, add [layered cards](layered_cards.md) and bake an SCCARDS2 capture. Load a matching capture after loading the level.

```js
const response = await fetch("./cards.bin")
if (!response.ok) throw new Error("Missing level capture")
engine.setSurfaceCache(new Uint8Array(await response.arrayBuffer()))
engine.configureSurfaceCache({ diffuse: 1, specular: 1, emission: 1, view: 0 })
engine.draw(1 / 60)
console.table(engine.lightingStats().surfaceCache)
```

`diffuse` and `specular` are mix weights in [0, 1]. `emission` scales the captured emitters from 0 to 128. Each call sets the complete configuration with the defaults above. Set both weights to zero for the previous lighting path. Pass `null` to `setSurfaceCache` to detach it. A malformed upload leaves the previous capture in place. The optional CPU [radiance field](radiance.md) has its own switch.

Rust exposes `Engine::set_surface_cache`, `configure_surface_cache` and `surface_cache_stats`. In the native player, pass `--surface-cache cards.bin` with the corresponding `--level`. Use `--no-radiance` to isolate the GPU contribution. The browser and native player share the [render plan](../src/render/cache.rs). OpenGL and WebGL 2 use GLSL. Add `webgpu` to package the [WGSL path](webgpu.md) for a compatible module set. Read `engine.backend` to identify the active device.

## Inspect a frame

Press **R** in Lower Sector. **Screen probes** and **World rays** switch the two contributions independently. **Lighting view** offers the diagnostic modes below. The same names work as `?lighting=` values on the scene page. Use `classic` to start with both off.

| View | Query | What to look for |
| ---: | --- | --- |
| 0 | `lit` | Composited frame |
| 1 | `probes` | Filtered diffuse probe grid |
| 2 | `gloss` | Reflected light from the world trace, requires `reflections` |
| 3 | `coverage` | Pink marks unresolved visible surfaces inside the inspected scene |
| 4 | `cards` | Cached outgoing light on captured surfaces |

`lightingStats().surfaceCache` reports grid dimensions, pitch, card count, persistent upload bytes, an update counter, whether the light pass ran this frame, the active probe dimensions, history availability and whether glossy tracing ran. `staticBytes` excludes the output atlas and frame targets.

## How a frame is built

1. **Capture.** Each occupied cell stores one small projected surface, sampled at four positions. It records diffuse colour, normal, coverage, depth and emission. A distance field lets a ray skip empty cells. Close to surfaces, the [tracer](../shaders/card_trace.glsl) checks local geometry to reject false hits.
2. **Relight.** The [light pass](../shaders/card_light.frag) evaluates direct sun and local lights with finite shadow traces, approximate sky and emission. A [shared exponent](card_gpu.md#passes-and-verification) preserves dim outgoing light in the existing RGBA8 atlas. A camera move alone needs no relighting. A changed lamp updates the box enclosing its old and new ranges. Sun, sky or global emission changes invalidate the whole atlas. Reordering otherwise identical light slots does no work.
3. **Gather.** A [screen probe](../shaders/screen_probe.frag) traces cosine-weighted rays against visible depth and lighting. Failed screen traces continue in the captured world for up to 26 m. Four, six or eight rays run at a spacing of 12, 10 or 8 render pixels at quality levels 1, 2 and 3. Fresh history and light edits double the samples. Level 0 bypasses this path.
4. **Filter.** A [5 × 5 neighbourhood](../shaders/probe_filter.frag) rejects nearby probes on unrelated surfaces. The previous projection supplies up to four reprojected taps. Depth rejection and neighbourhood clipping limit trails. The history weight drops from 0.89 to 0.48 on a light edit and to zero on a cut or resize. The [indirect pass](../shaders/indirect.frag) uses normal and tangent-plane distance to blend the probe estimate with the local fallback.
5. **Reflect.** At quality 2 and above, [half-resolution rays](../shaders/world_gloss.frag) trace up to 42 m for glossy surfaces. Rough, distant and poorly covered hits lose influence. The [resolve](../shaders/composite.frag) uses the world trace for the remaining weight after screen-space reflection. Both replace part of the same prefiltered environment contribution.

## Costs and limits

The optional [radiosity solver](radiosity.md) transfers light between the captured surfaces before the screen and world rays sample them. It runs in bounded slices on WebGPU, WebGL 2 and desktop OpenGL. Without that module the atlas contains direct lighting and emission.

Lower Sector has 197,171 captured cells in a 60 × 30 × 60 m region. The original single-projection capture used 18,468,864 bytes of static GPU inputs. The [layered capture](layered_cards.md) adds a second projection at 15,000 cells and uses 19,240,960 bytes. See [measurements for both profiles](../benchmarks/Surface/README.md). Light edits cost more than steady frames. The capture has finite extent and one projection per cell by default. Thin geometry and occluders smaller than a sample can leak light. Screen traces can see moving geometry. The optional [moving occluders](card_occluders.md) module adds up to eight opaque box actors to off-camera rays. Lightwell uses it for the sliding shutter. Arbitrary moving meshes still have no off-camera representation.

The world pass stores diffuse light and emission. It cannot reproduce a chain of mirror reflections. The live scene may also have baked lighting and a CPU probe field. These estimates overlap and are tuned together. The test room isolates the GPU path so it can be checked without those other contributions.
