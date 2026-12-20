# Weather

The optional `weather` feature adds drifting clouds, cloud shadows, rain, illuminated ground mist and a reflective road film. In [Nightshift](nightshift.md), press **1**, **2** or **3** to switch between rain, wet pavement and dry pavement. The [game](../examples/lab/night.js) blends between modes over 1.6 seconds.

Enable `weather` in a [game manifest](modules.md), a `build.py --modules` list or Cargo features. It brings in `water` and `particles`. There is no dependency on volumetric lighting, temporal antialiasing, a sky texture or external assets.

For a volumetric cloud layer and scripted lightning, select [`storm_sky`](storm_sky.md). It shares the weather controller and requires no additional textures.

## Change the weather

Send a target once when the weather changes. Keep drawing with the simulation time step. A new target during a fade starts from the currently displayed values. A zero-duration change takes effect immediately.

```js
// Start a squall over two seconds.
engine.setWeather({
    rain: 0.82, wetness: 1, clouds: 0.82, mist: 0.54, wind: [1.2, 0.35]
}, 2)
```

Read `engine.weatherState()` for the current values. To end the squall later, call `engine.setWeather({rain: 0, mist: 0.2}, 3)`. Omitted fields keep their current values, so the road stays wet. Call `engine.setWeather(null)` to return to the level settings.

| Parameter | Range | Effect |
| --- | --- | --- |
| `rain` | 0–1 | Number and brightness of falling drops, frequency of puddle impacts |
| `wetness` | 0–1 | Amount of reflective film, independent of rain |
| `clouds` | 0–1 | Coverage of the moving cloud layer and its projected shadows |
| `mist` | 0–1 | Low-lying haze and the visible scatter around local lights |
| `wind` | X and Z, each −32 to 32 m/s | Wind velocity in world axes |

The browser validates these values. In Rust, the [controller](../src/weather.rs) bounds each field and replaces nonfinite components with zero. For example, start a transition when the player enters a rainy district.

```rust
use schwartz::{engine::Engine, weather::Conditions};

fn enter_district(engine: &mut Engine) {
    engine.renderer.weather.transition(Conditions {
        rain: 0.82,
        wetness: 1.,
        clouds: 0.82,
        mist: 0.54,
        wind: [1.2, 0.35],
    }, 2.);
}
```

Use `weather.current()` to read the applied state, `weather.set(Conditions::CLEAR)` to clear the effects and `weather.follow_scene()` to follow the level again on the next draw. An explicit override belongs to the renderer. It leaves the serialized scene and gameplay physics unchanged.

### Existing levels

The default controller follows the level. With `WATER_ON = 2`, `WATER` gives the film elevation and `MOTES / 2` gives the rain intensity. Wetness starts at 1. Clouds and mist start at `0.24 + 0.64 × rain` and `0.08 + 0.56 × rain` respectively. Wind follows the authored `WIND` value along the XZ vector `[0.62, 0.18]`. Other water modes leave the new weather effects off until requested.

Place the wet plane just above a flat road. Nightshift uses 0.006 m above the road. An explicit positive wetness enables the film on a dry level. An existing lake (`WATER_ON = 1`) keeps its regular water surface. It can receive falling rain, but the road film never replaces the lake.

## How it works

The [shader](../shaders/weather.glsl) shares one advected cloud field between sky shading and the sun’s projected shadow. The controller integrates the wind over each smooth transition, including any portion of a frame after the transition ends. Changing the wind therefore changes motion without displacing the whole sky at once.

Three overlapping periodic rain volumes span 16, 32 and 64 m horizontally and 8, 16 and 32 m vertically. They fade at their boundaries. The GPU projects each droplet’s path over a short shutter interval, including camera translation and rotation. A camera cut, long time step or teleport disables the old view’s contribution. [Particle fragments](../shaders/particles.frag) test interpolated distance against scene depth. Local point lights tint the streaks and illuminate the mist. Puddle rings expand and fade in world space.

A 16 × 8 grid assigns a 32-bit mask of relevant mist lights to each tile. The CPU bounds each elongated light volume against the tile planes. The shader integrates the portion of a ray inside each volume up to the nearest visible surface. Weather adds 576 bytes to the frame uniform block, including 512 bytes of tile masks, and reuses the particle draw and existing render targets. Enabling the wet plane can also enable the planar reflection pass.

On WebGPU, build with `--modules webgpu,weather` and pass `{backend:"webgpu"}` as the third argument to `createEngine`. The [WGSL particle pass](../web/gpu/particles.wgsl) draws the rain and active splashes together in one additive HDR draw. It reads opaque depth and preserves the depth stored in the destination alpha channel for temporal filtering. [Atmosphere and road shaders](../web/gpu/weather.wgsl) reuse the Rust tile masks and the water pass’s mirror. The smaller `webgpu,particles` build supports ambient motes and splashes alone.

[Neon Run’s tyre spray](../examples/neon/spray.js) is a vehicle effect in the example. Both browser renderers reconstruct its wake from the last 18 rear axle samples, blend over the presented frame and test opaque scene depth at the active render scale. Seeking the camera replays the axle samples without submitting the intermediate draws.

| Quality | Max rain strips | Local mist lights | Impact grids | Planar reflection |
| --- | ---: | --- | ---: | --- |
| 0 | 3,200 | No | 1 | No |
| 1 | 8,400 | Yes | 1 | Yes |
| 2 | 16,800 | Yes | 2 | Yes |
| 3 | 26,400 | Yes | 2 | Yes |

At nonzero intensity the draw budget scales with the square root of `rain`. Many strips lie outside the current view and never reach rasterization. Quality 0 still darkens the wet bed without drawing a reflected camera.

### Limits

- The cloud deck is projected at 240 m world elevation. Its influence fades near that height. High-altitude flight through clouds needs a different volume model.
- The film uses one horizontal plane. Puddle rings are procedural and independent of individual falling drops. The module does not simulate drainage, sloped runoff, roof shelter or accumulation.
- Local shafts approximate scattering with ellipsoids around point lights. Camera-visible depth clips the shafts. Light-to-sample occlusion and multiple scattering are omitted.
- The controller uses simulation time. A zero time step freezes advection and transitions. `rewind_effects()` clears the previous view and restarts an in-progress fade at its origin.

## Check the result

The [WebGPU browser test](../tests/weather_webgpu.mjs) uses Playwright and a small road scene. It reads linear HDR samples to verify additive blending, cloud shadows, illuminated mist, a reflective wet surface and the change in rain streaks across a camera cut. It also checks particle counts at every quality level, weather transitions and restoration of the level settings.

```sh
node tests/weather_webgpu.mjs
node tests/weather_webgpu.mjs --hardware
python3 build.py --compact --modules webgpu,particles --sdk-only --sdk target/particles.mjs
node tests/weather_webgpu.mjs target/particles.mjs
```

Run the following from the repository root with an offline Rust installation and the Linux player’s EGL dependencies. The final flag takes rain, wetness, clouds, mist, X wind and Z wind, in that order.

```sh
cargo test --locked --offline --no-default-features --lib \
    --features weather weather:: -- --nocapture
cargo run --locked --offline --release --no-default-features \
    --features levels --example slipstream -- target/night.scw --night
cargo build --locked --offline --release --no-default-features \
    --features desktop,levels,weather,finishes,indirect,upscale,bloom,reflections \
    --bin schwartz-player
target/release/schwartz-player --level target/night.scw --headless \
    --benchmark --frames 120 --quality 2 --scale 100 --size 1440x900 \
    --weather 0.825,1,0.768,0.542,1.17,0.34
```

For a fixed camera, replace `--benchmark --frames 120` with `--frames 45 --capture target/night.ppm`. Use the other weather values in the table for matched comparisons.

The [tests](../src/weather/tests.rs) check interrupted transitions, wind integration, periodic boundaries, per-quality budgets, camera cuts, uniform layout and preservation of existing water modes. A separate ray–ellipsoid calculation found 75,856 intersections across 40 randomized cameras. Every corresponding tile included the light.

### Linux measurements

The following local run used AMD Radeon integrated graphics (Rembrandt, Mesa radeonsi), quality 2, 1440 × 900 pixels and 100% render scale. The player warmed up for 10 draws and synchronized the GPU after each of 120 frames on the same camera path. The second sweep reversed the order. Times include the entire frame. They vary with system load and hardware.

| Weather argument | Median, first sweep | Median, second sweep | 95th percentile, first and second |
| --- | ---: | ---: | ---: |
| Dry `0,0,0,0,0,0` | 6.23 ms | 6.79 ms | 8.41 / 7.36 ms |
| Wet `0,1,0.24,0.08,1.17,0.34` | 7.62 ms | 7.46 ms | 9.91 / 8.00 ms |
| Rain `0.825,1,0.768,0.542,1.17,0.34` | 7.64 ms | 7.77 ms | 9.99 / 8.32 ms |

A separate test of the mist optimization used the level’s default weather. Reusing the broader point-light masks gave medians of 8.29 and 7.92 ms. Tighter mist masks gave 7.41 and 7.60 ms. Six paired RGB captures covering 4,176,000 pixels matched byte for byte, including a moving camera and two upscaled views. These measurements cover the native renderer. Browser and mobile costs depend on the target device.
