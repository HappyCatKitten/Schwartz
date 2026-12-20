# Gerstner ocean and buoyancy samples

The optional `swell` module brings in `ocean` and `water`. WebGL 2 and WebGPU trace a pair of displaced wave trains in the scene's Y-up, metre-scale world. Rust evaluates the same motion for hull contacts. The optional `storm_sky` module supplies sky reflections, cloud attenuation and lightning.

```sh
python3 build.py --sdk-only --modules webgpu,swell,storm_sky,shadows,cinematic --sdk sea.mjs
```

```js
import {createEngine} from "./sea.mjs";
const e = await createEngine(canvas, 0, {backend:"webgpu"});
e.settings[9] = 4;       // Mean water elevation in metres.
e.settings[38] = 3;      // Ocean.
e.updateSettings();
e.setSwell({intensity:0.65});
const contact = e.sampleSwell(3.1, -2.6);
const surfaceY = e.settings[9] + contact.height;
```

`e.setSwell()` selects the two source wave trains with unit global gains, foam gain 1, roughness 0.15 and clarity 0.75. `e.setSwell(null)` restores the previous ocean and disables sampling. A build that omits the module has no new methods, shaders or uniform storage. The renderer applies the preset only in ocean mode. The CPU field can run before a scene has water enabled.

## Parameters and clocks

Both waves use angular frequency in radians per second. Positive phase means the crests move **against** the normalized direction vector.

| Parameter | Wave A | Wave B |
| --- | ---: | ---: |
| XZ direction | [1, 0.1] | [0.3, 0.96] |
| Amplitude in metres | 0.6 | 0.3 |
| Wavelength in metres | 30 | 15 |
| Speed in rad/s | 0.7 | 1 |
| Steepness | 0.18 | 0.12 |

```js
const ranges = {
    amplitude:[0.55,1.75], speed:[0.65,1.45], steepness:[0.75,1.2],
    foam:[0.5,1.6], roughness:[0.12,0.6], clarity:[1,0.45]
};
e.setSwell({intensity:0.7, ranges, time:2.5, direction:0.1,
    waveA:{wavelength:30}, waveB:{direction:[0.3,0.96]}});
```

- `intensity` interpolates all six ranges linearly from 0 to 1. The pairs above are the defaults. Override only the pairs you need. Supplying `ranges` alone selects intensity 0.375.
- Global `amplitude` and `speed` multiply each train. Explicit gains override their interpolated values. Setting amplitude alone derives a material blend from `clamp((amplitude - 0.55) / 1.2, 0, 1)`.
- Global `direction` rotates both trains in radians from +X towards +Z. Individual `waveA` and `waveB` fields accept `direction`, `amplitude`, `wavelength`, `speed` and `steepness`. Explicit per-wave steepness overrides the interpolated scale on that train.
- By default the engine clock advances both waves and surface detail. A nonnegative `time` in seconds fixes the phase for a replay frame. Setting `time` to −1 restores the engine clock. A third argument to `sampleSwell(x,z,seconds)` selects a sample time without changing the rendered clock. When animating speed, accumulate phase time in the simulation and use a unit speed to avoid discontinuities.
- A preset replaces the previous preset. Invalid parameters throw before changing the active field. Input bounds include wavelengths 2–163.82 m, effective amplitude 0–4.095 m per wave, individual steepness 0–1, foam gain 0–2.54 and roughness and clarity 0–1. To avoid a folded surface the summed strain must be at most 0.44 and the summed absolute slope at most 1.

## Sampling the moving surface

For normalized direction **d**, wavelength λ, amplitude A, steepness Q and angular frequency ω, define k = 2π / λ and phase θ = k **d**·**p** + ω t on the undisturbed horizontal plane. Each train adds A sin θ vertically and Q A **d** cos θ horizontally. A particle's velocity follows by differentiating these offsets in time. Compression is one minus the determinant of the horizontal displacement Jacobian. The normal uses the source slope convention.

```rust
use schwartz::swell::Swell;
let swell = Swell::default();
let field = swell.at(2.5);
for (x,z) in [(1.4,4.9),(-1.4,4.9)] {
    let point = field.sample(x,z);
    let surface_y = 4.0 + point.height;
    let water_velocity = point.velocity;
}
```

Call `Swell::valid()` on custom presets before using them. `Field::particle(x,z)` follows the particle originating at XZ. `Field::sample(x,z)`, `Swell::sample(x,z,seconds)` and the JS sampler solve the inverse horizontal motion for contacts fixed in world coordinates. The Rust sampler performs up to four Newton steps. Returned height is relative to mean water. Velocity is the fluid velocity in m/s. JavaScript returns normal and velocity in [X,Y,Z] order, plus height and compression. A disabled field returns `null`.

## Rendering and limits

The wave field adds 16 bytes to the frame block and no textures. Each train stores heading and eye-relative phase in 16-bit turns. The other word stores wavelength in 2 cm steps, amplitude in mm and steepness in percent. The fractional bits of the otherwise discrete ocean mode carry three material controls with increments of 0.02 for foam and 0.01 for roughness and clarity.

The primary ray starts at the wave-height envelope. Up to 20 curvature-dependent steps and three bracket refinements find a surface crossing, including waves above horizontal sightlines. Occluding geometry limits the search. Very long or unresolved rays fall back to the mean plane, with displacement fading from 230 to 980 m. The surface is single-valued, so it cannot produce overturning breakers. A submerged camera receives attenuation of the opaque bed. This renderer does not trace the underwater side of the water-air interface.

Short wind ripples, lacy crest foam and contact foam affect shading only. At quality zero, reflected sky replaces the planar capture. Quality levels above zero use the capture where available. Displaced normals, Fresnel reflection, depth-dependent transmission and visibility of the sun contribute to the resolved color. The renderer retains the hit's logarithmic distance for temporal reconstruction.

### Rain impacts

With both `swell` and `storm_sky` enabled, `e.setWeather({rain:0.7})` drives two populations of expanding capillary rings and brief white impact crowns. These events follow the horizontal wave motion and the weather simulation clock. They are statistically distributed, independent of the visible streak particles. The intensity changes their density. The packet fades with the screen footprint and vanishes by 26 m. Rain changes the shading normal and light response only. Physics samples and hit depth remain unchanged.

## Reproduction

```sh
cargo test --locked --lib --features swell,storm_sky
python3 tools/check_modules.py --plan-only
node tests/water_gpu.mjs --swell
node tests/water_gpu.mjs --swell --hardware
node tests/water_gpu.mjs --timing --hardware
```

The browser tests use the same Playwright and Chromium environment variables as the water suite. The fixture checks the Wasm sampler against an independent particle calculation at 120 locations. A separate ray scan steps every 10 cm with eight bisections. It compares first hits against the resolved GPU depth at 320 × 180. The test also checks disabled mode, malformed input, motion, immersion, all four quality levels, resizing, temporal history and isolated changes to foam, roughness and clarity.

On the test AMD RDNA 2 adapter, both WebGPU and WebGL 2 passed. The two scans had 297 and 269 intersections. The second captured 37 hits above the horizontal. WebGPU had zero first-hit errors over 1% using absolute distance error divided by (1 m + reference distance). Its 95th percentiles were 0.1884% and 0.1539%. SwiftShader also passed both APIs.

The rain test holds wave time and wind fixed and suppresses only the airborne particle draw. Between two frames 48 ms apart it counted 95 pixels with a scene-linear green change above 0.055 at rain 0.22, and 440 pixels at rain 1 on AMD WebGPU. The dry scene and the distant scene at camera height 33 m had no changes. All depths stayed fixed.

### WebGPU time on AMD RDNA 2

These timings predate the optional rain impacts. The timing mode requests the `profiling` feature and timestamp queries. It alternates the legacy and displaced ocean in the same 1280 × 720 SDK with a fixed camera, no actors, TAA, sky, shadows and weather. Each trial reports the median of five eight-frame batches. These results are the median of three trials. They measure GPU frame time from the first render pass through presentation. They exclude JavaScript, Wasm simulation, browser scheduling and vessel rendering.

| Quality and sky | Original ocean | Swell | Extra time |
| --- | ---: | ---: | ---: |
| 0, daylight | 2.576 ms | 2.696 ms | 0.120 ms |
| 2, daylight | 3.540 ms | 3.664 ms | 0.124 ms |
| 3, daylight | 4.321 ms | 4.437 ms | 0.116 ms |
| 3, overcast and rain | 3.708 ms | 3.982 ms | 0.274 ms |

These numbers are specific to the fixture and adapter. The cost depends on the water's screen coverage, wave steepness and how often the ray looks along the surface. The daylight preset used intensity 0.4 and the storm preset used 1.
