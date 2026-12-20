# Exposure and film colour

Add `exposure` to use the camera meter on WebGL 2 or native OpenGL. Include `webgpu` for a compatible WebGPU build. A new engine starts on its existing manual settings. In the [showcase](https://happycatkitten.github.io/Schwartz/#upgrades/6), press **R** to switch Auto exposure and Film colour independently.

```js
engine.setExposure({
    key: .125, minEV: -.85, maxEV: 1.55, strength: .46,
    brighten: 1.5, darken: 3,
    grade: .78, warmth: -.1, tint: .075, toe: -.14,
    shadows: [-.42, -.34, 1.3],
    midtones: [-.21, .01, .64],
    highlights: [.07, .06, -.06]
})
```

Calling `setExposure` replaces the preset. An empty object enables the defaults. Pass `null` to restore the previous manual pipeline. The engine rejects unknown keys, non-finite numbers, inverted limits and out-of-range values before changing the camera.

| Setting | Default | Range and effect |
| --- | --- | --- |
| `key` | 0.18 | Target scene luminance from 0.001 to 2 |
| `minEV`, `maxEV` | −2, 2 | Limits in stops within −8 to +8 |
| `strength` | 1 | Multiplies the clamped correction by 0 to 1. Zero skips both meter passes. |
| `brighten`, `darken` | 1.5, 3 | Exponential rates per second from 0.01 to 20 |
| `grade` | 1 | Mix from the original response at 0 to the film curve at 1 |
| `warmth`, `tint` | 0, 0 | White balance from −1 to 1. Positive values add amber and magenta respectively. |
| `toe` | 0 | −1 to 1. Increasing it lifts dark tones. |
| `shadows`, `midtones`, `highlights` | [0, 0, 0] | RGB gain in stops, each channel from −2 to +2 |

Rust accepts the first ten scalar values in table order through `Engine::set_exposure(Some(values))`. For three-band colour use `Engine::set_graded_exposure(Some(values), [shadows, midtones, highlights])`. Pass `None` to `set_exposure` to switch off.

## How a shot is metered

1. A 32 × 18 target samples 16 stratified points per tile. The fixed pattern varies between tiles to avoid repeatedly hitting the same part of a window grille. Black borders have zero weight.
2. A second pass builds 24 bins of tile log luminance with extra weight near the centre. The middle 84% drives a single correction for the frame. Small bright sources and deep shadows have limited influence. The approximation can still change if large areas of the frame switch between sky and ground.
3. Two alternating single-pixel targets retain the exposure. The GPU follows the target with `1 − exp(−rate × elapsed)`. Camera resets, time reversal, gaps over half a second and changed presets restart directly at the new target. For a scripted cut, set `engine.reset = true` before drawing the new view.
4. Presentation adds manual exposure compensation in stops. The film curve changes white balance and overlapping tonal bands, then compresses bright colours together to retain hue. The meter never reads display pixels back to the CPU.

The meter samples the renderer's working buffer. RGBA8 fallback devices lose the original luminance of clipped highlights. The correction is global, so a dark subject against bright sky may still require manual compensation.

The WebGPU [meter](../web/gpu/meter.wgsl) writes the same 32 × 18 grid. A single compute workgroup builds 64 local histograms, reduces the 24 weighted bins in parallel and writes the next exposure directly to a 1 × 1 texture. The 12 KiB shared histogram requires neither a readback nor an extra queue submission. The optional [cinematic lens](../web/gpu/cinematic.wgsl) combines rigid-body and camera motion, depth-tested aperture samples and horizontal glare. Both effects also work independently.

Run `node tests/film_gpu.mjs --hardware` to compare exposures and displayed centre pixels with WebGL 2, or omit `--hardware` for the SwiftShader WebGPU adapter. The test covers brightening and darkening rates, frozen time, history resets, compensation, white balance, mixed luminance and aperture response. Only the test reads metering state back to the CPU.

The standalone checks in `tests/meter_gpu.mjs`, `tests/grading_gpu.mjs` and `tests/exposure_host.mjs` exercise the passes, cut behaviour, 30/60/120 Hz histories, three colour bands, glare and both buffer formats. See [browser setup](../tests/showcase/README.md).
