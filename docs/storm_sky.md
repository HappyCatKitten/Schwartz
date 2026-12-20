# Volumetric marine skies

`storm_sky` replaces the flat cloud layer in the optional [weather](weather.md) module. Moving clouds can cast shadows, darken indirect skylight and appear in water and glossy reflections. An explicit lightning sample illuminates the cloud interior, adds a forked discharge and brightens exposed surfaces. **Lightning stays off until requested.** A game can omit it entirely for viewers sensitive to flashes.

The same material runs in WebGL 2, native OpenGL and WebGPU. No noise texture, external art, extra pass, sampler, framebuffer or additional frame uniform is required. Games that keep `weather` alone retain the original renderer and API.

```sh
python3 build.py --compact --modules webgpu,storm_sky,ocean,bloom,taa \
  --sdk-only --sdk dist/marine.mjs
```

## Weather controls

Use the existing normalized cloud, mist and rain levels. The wind vector is in world X and Z metres per second. Submit a target once and call `draw(dt)` with elapsed seconds. The weather controller integrates drift through the transition. A zero cloud fraction with no lightning bypasses the cloud renderer. Use an ocean surface at `WATER_ON = 3` for waves or select ordinary water independently.

```js
engine.setWeather({
    clouds: .38, rain: 0, mist: 0, wetness: 0, wind: [3, 1]
});

// Later, ease into a squall over six seconds.
engine.setWeather({
    clouds: .86, rain: .35, mist: .15, wind: [11, 3]
}, 6);
```

These starting points are the hand-tuned presets in the [browser fixture](../tests/storm_sky.mjs). The final two columns are separate scene settings. Use `engine.settings[3]` and `engine.settings[4]` followed by `engine.updateSettings()` to edit them. A weather transition does not animate those two settings.

| Look | Clouds | Rain | Mist | Sun elevation | Sun power |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clear with broken cumulus | .38 | 0 | 0 | 21° | 5.5 |
| Cloudy | .58 | 0 | .03 | 28° | 5.1 |
| Fog | .64 | 0 | .58 | 32° | 1.8 |
| Rain | .73 | .22 | .21 | 24° | 2.7 |
| Storm | .86 | .35 | .15 | 18° | 1.2 |
| Heavy storm | .96 | .49 | .21 | 18° | 1.8 |

The fixture looks down −Z from 2.45 metres above water, with a 56° vertical field of view, a camera pitch of 0.13 radians and the sun at −21° azimuth. It uses distance fog of .016 for the fog preset and .0028 otherwise. The water plane and island geometry remain separate from the cloud system.

## Script a distant strike

Supply an absolute age in seconds for each frame. This makes the bolt stable through pause, seek and replay. Azimuth is a compass bearing in degrees, with 0 toward −Z and +90 toward +X. Strength is a normalized scalar from 0 to 1, default 1. Each sample holds until the caller updates it. Passing `null`, zero strength or an age of at least 1.2 seconds clears the strike. A new weather target leaves the separately controlled lightning sample intact.

```js
function sampleStrike(engine, time, startTime, flashesEnabled) {
    const age = time - startTime;
    engine.setLightning(flashesEnabled && age >= 0 && age < 1.2
        ? {azimuth: 11, age, strength: .8}
        : null);
}
```

The native equivalent for a frozen sample is `engine.renderer.weather.set_lightning(11., 0.04, 0.8)`. The first stroke peaks at roughly 40 ms. A smaller return stroke follows, then the cloud glow decays. An angular channel anchored to the horizon drives a trunk and up to four tapering branches. A broad lobe around the same heading lights the cloud and its reflected image. This is a distant atmospheric effect. It does not choose a ground impact, trigger sound or simulate lightning damage.

The controller packs the 12-bit heading, 7-bit age in centiseconds and 5-bit strength into one exactly representable float. It reuses the quality-dependent streak compensation field. In this build the particle shaders recover the same compensation from the existing quality index. Changing or clearing a strike refreshes the reflected view immediately, even when a stationary camera would normally reuse it at quality 1 or 2.

## Cost and limits

A procedural 3D lattice advects over a repeating 4096 m horizontal domain. Clouds occupy a finite layer above the water plane. Its base lowers and thickness increases with storm strength. Nested radial shells integrate opacity and single scattering front to back. Sampling at fixed distances avoids repeatedly projecting the same cloud altitude across neighboring rays. Dense regions terminate early. Higher qualities add erosion octaves and more sunward density samples. The cloud shadow uses an approximation of the same low-frequency field.

| Engine quality | Maximum camera samples | Maximum reflected samples |
| --- | ---: | ---: |
| 0 | 5 | 3 |
| 1 | 8 | 4 |
| 2 | 11 | 5 |
| 3 | 15 | 6 |

The direct view has the highest cost. Use quality 2 for an interactive starting point and quality 3 for stills. Very rough reflections fall back to the attenuated sky. The renderer is designed for observers below the deck, without a planetary atmosphere, cloud-top flight or persistent cloud simulation.

Two WebGPU runs on an AMD RDNA 2 integrated GPU gave these representative median **full frame GPU times** with the basic ocean, bloom and TAA. The fixture contains no island geometry. Each case used eight warm-up frames per build and five alternating nine-frame batches. Results depend on GPU, driver, camera and the rest of the scene.

| Resolution and quality | Conditions | Weather | Storm sky |
| --- | --- | ---: | ---: |
| 1280 × 720, Q3 | Zero cloud coverage | 1.58 ms | 1.63 ms |
| 1280 × 720, Q1 | Broken cumulus | 1.90 ms | 3.88 ms |
| 1280 × 720, Q2 | Broken cumulus | 1.99 ms | 5.35 ms |
| 1280 × 720, Q3 | Broken cumulus | 2.07 ms | 7.14 ms |
| 1280 × 720, Q3 | Heavy storm | 2.21 ms | 6.22 ms |
| 1280 × 720, Q3 | Heavy storm with strike | 2.21 ms | 6.43 ms |
| 1920 × 1080, Q2 | Broken cumulus | 4.33 ms | 11.81 ms |
| 1920 × 1080, Q3 | Broken cumulus | 4.43 ms | 15.68 ms |

The weather baseline does not render a discharge. Its storm and strike rows use the same rain and cloud parameters. Adding a strike to the volumetric storm cost about 0.21 ms at 1280 × 720 on this device. The compact profiled WebGPU SDK increased by approximately 13.4 kB in this build.

## Reproduce

```sh
cargo test --release --features storm_sky,ocean weather::tests --lib
cargo test --release --features desktop,storm_sky,ocean --test storm_native -- --ignored
node tests/storm_sky.mjs
node tests/storm_sky.mjs --hardware --extended
node tests/storm_sky.mjs --hardware --save=dist/storm --benchmark
```

The native test requires a headless OpenGL context. The browser test uses Playwright and Chromium, with optional `SCHWARTZ_PLAYWRIGHT` and `CHROME_BIN` paths. It compares zero-coverage rain against the ordinary weather module, checks all four qualities, wind drift and rewind, strike heading, the reflected flash and expiry on both backends. The extended run adds imported surfaces, shadow pages, local captures, glass and other optional effects. Timing additionally requires WebGPU timestamp queries. Each timing array lists GPU frame, mirrored lighting, main lighting, resolve and CPU submission in milliseconds.
