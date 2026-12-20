# Horizon ambient occlusion

The optional `horizon_ao` module adds short-range contact shading from the visible depth buffer. It runs on WebGPU, WebGL 2 and native OpenGL. The standard `indirect` pass remains the default. For Lower Sector, use the half-resolution setting first. Full resolution is useful for railings, pipes and distant gaps that fall between half-resolution samples.

## Enable it

```sh
python3 build.py --compact --modules webgpu,horizon_ao --sdk-only --sdk /tmp/scene.mjs
```

```js
engine.setHorizonAO({radius:1.6, strength:1, thickness:0.15, full:false})
engine.debug = 3  // Inspect the unscaled visibility field
engine.debug = 0  // Return to normal shading
engine.setHorizonAO(null)  // Restore standard screen-space AO
```

In a native build, enable Cargo features `desktop,horizon_ao` and use the Rust API.

```rust
use schwartz::render::horizon::HorizonAO;

engine.set_horizon_ao(Some(HorizonAO::default()))?;
engine.set_horizon_ao(None)?;
```

| Setting | Default | Meaning |
| --- | --- | --- |
| `radius` | 1.6 m | Maximum useful range in world space, from 0.05 to 8 m |
| `strength` | 1 | Multiplier on scene AO strength, from 0 to 2. Zero disables both AO methods |
| `thickness` | 0.15 m | Depth support expected for an isolated sample, from 0.005 to 2 m. Reduce it to limit halos from thin foreground objects |
| `full` | false | Trace every internal pixel when true, one in each 2 × 2 block otherwise |

Passing `{}` selects all defaults. Invalid options leave the previous settings in place. Changing modes resets temporal accumulation. The scene AO control (`settings[17]`) can still disable shading. Quality 0 falls back to the standard pass. A disabled horizon pass uses one RGBA8 placeholder texel for sampler validation. Omitting the module removes its shaders, bindings, target, settings and API.

## Rendering

A separate pass reads the current opaque normals and depth just before main lighting. It builds paired arcs around the camera direction at each receiver. The inverse projection establishes the world-space pixel footprint in each slice, including foreshortening. Successively larger steps look for a rise over the local tangent. The test uses a finite support radius, estimates a sharp step between taps, and discounts an isolated silhouette unless adjacent hits support a coherent surface. Trace lengths stop at the edge of the image or 144 pixels. The sampling pattern is fixed in screen space, so a stationary, unjittered view has no time-dependent noise.

On each arc the shader integrates the blocked part of the cosine-weighted hemisphere. Its first directional moment gives a bent normal pointing towards open space. Target 62 stores the octahedral normal in RG and two digits of occlusion in BA. Zero alpha denotes empty sky. The buffer takes four bytes per texel with no extra history. At 1920 × 1080 it needs 2,073,600 bytes at half resolution or 8,294,400 bytes at full resolution, excluding driver alignment. Each dimension follows the internal render scale.

| Quality | Slices | Taps per side | Maximum trace taps per receiver |
| --- | ---: | ---: | ---: |
| 1 | 2 | 4 | 16 |
| 2 | 4 | 5 | 40 |
| 3 | 5 | 6 | 60 |

The lighting pass reconstructs visibility using four neighbouring samples or a five-sample cross. Weights compare surface normals and local plane error to avoid smearing across silhouettes. Material AO and baked sky visibility reduce the extra attenuation in dark cavities. For glossy materials, the reflected view direction is tested against the bent visibility cone. Rough materials approach the diffuse result. Reflection hits replace the same attenuated environment contribution, so tracing a reflection cannot subtract an unattenuated fallback from an already darkened surface.

The effect leaves direct sunlight, active local lights and emissive radiance untouched. A baked lamp contribution stored in an irradiance atlas counts as ambient. Existing screen probes, world rays and the RGB indirect gather continue to supply returned light. Setting the legacy AO multiplier to zero inside the frame avoids a second darkening of the whole resolved image. Mirror and glass passes use their existing material models.

Only visible opaque geometry can contribute. A short hidden wall, an object behind the viewer or the far side of a prop can be missed. The radius is a cutoff, with earlier loss of accuracy when the object fills the screen. The method cannot replace distance-field tracing or surface cards. Use diagnostic 3 to distinguish the contact shading from the scene's other shadows. Standard diagnostic 3 uses its own contrast boost, so its grey levels do not measure equal energy.

## Reproduction

The browser tests use Chromium and Playwright. Set `SCHWARTZ_PLAYWRIGHT` to an external installation and `CHROME_BIN` to an alternate Chromium binary if needed. The city commands read a locally unpacked Lower Sector showcase with `index.html` and `chunks/`. They use the original two camera poses, the compact texture set, card lighting, the film preset and the WebGPU render graph.

```sh
cargo test --release --features horizon_ao --lib horizon::tests
cargo test --release --features desktop,horizon_ao --test horizon_native -- --ignored
node tests/horizon_ao.mjs
node tests/horizon_ao.mjs --hardware
node tests/local_lighting_webgpu.mjs --hardware --sector "$SECTOR" --horizon /tmp/contact --day
node tests/local_lighting_webgpu.mjs --hardware --sector "$SECTOR" --horizon /tmp/contact
node tests/local_lighting_webgpu.mjs --hardware --sector "$SECTOR" --horizon /tmp/contact --day --timings
node tests/local_lighting_webgpu.mjs --hardware --sector "$SECTOR" --horizon /tmp/contact --day --timings --hd
```

The wall fixture integrates diffuse occlusion for a 0.45 m step across nine distances on a flat receiver. For each azimuth it evaluates the visible wall elevation and weights each differential by the receiver cosine, solid angle and a quadratic radial fade to 1.6 m. The half-resolution shader's mean absolute error was 0.0264 on AMD RDNA 2. At 0.6 m it estimated 0.0365 against 0.0707. The underestimation reflects sparse depth samples and conservative silhouette rejection. A 45 mm rail spaced 0.68 m in front of the receiver produced at most 0.056 occlusion averaged along the rail. Flat and tilted planes showed zero false occlusion. The test also checks activation, deactivation, render scale, the direction of the bent normal and preservation of emission, a point light and an unobstructed polished reflection.

### Lower Sector

These are two different comparisons. The full-resolution shader provides a reference for the sampling grid. The gallery's Unreal images provide a reference for camera alignment, materials and lighting. Neither is a measured ground truth for ambient occlusion.

The capture test saves matched 1920 × 1080 frames after 16 temporal samples. The following errors compare all scene-linear RGB channels after the fixed compression `x / (0.18 + x)`. Large differences count pixels whose mean absolute channel error exceeds 0.02 out of 2,073,600. These numbers compare the final HDR resolve, including indirect light and fog.

| Pose | Half vs full mean error | Large differences | Standard vs full mean error |
| --- | ---: | ---: | ---: |
| Street, day | 0.000219 | 1,043 | 0.005515 |
| Bridge, day | 0.000214 | 595 | 0.009151 |
| Street, rain | 0.000099 | 161 | 0.002124 |
| Bridge, rain | 0.000096 | 7 | 0.002775 |

The bridge utility box and pipes near pixel (1219, 491) show the strongest daytime change. The horizon method keeps lit metal brighter. The existing daylight preset was already brighter on average than the reference. Whole-frame mean absolute 8-bit RGB distance to the gallery's Unreal images changed from 21.01 to 21.41 for the street and 20.47 to 20.97 for the bridge. This effect alone does not improve the overall reference colour match.

### Performance

The timing mode leaves readback and PNG encoding out of the measured frames. Each case warms for 16 frames and measures 48 complete frames on AMD RDNA 2 with Chromium WebGPU and High quality. The bridge reverses the order of the three variants. CPU numbers measure submission. GPU timestamps include the complete frame. The table shows the median of three run medians in milliseconds.

| Camera and resolution | Standard GPU | Half GPU | Full GPU | Standard / half / full CPU |
| --- | ---: | ---: | ---: | ---: |
| Street 960 × 540 | 6.25 | 6.98 | 8.30 | 0.90 / 0.80 / 0.90 |
| Bridge 960 × 540 | 7.05 | 7.85 | 9.29 | 0.80 / 0.80 / 0.80 |
| Street 1920 × 1080 | 21.88 | 24.69 | 30.03 | 1.00 / 0.90 / 1.00 |
| Bridge 1920 × 1080 | 25.90 | 28.81 | 34.79 | 0.90 / 1.00 / 0.90 |

At 1080p the half-resolution pass took about 2.8–2.9 ms extra here. Most frames looked similar to full resolution after temporal reconstruction. The gain from finer sampling depends on the camera and screen coverage. Downscaling the internal frame also reduces the work.

For moving feet, wheels and props, see [contact shading](contact.md) for the controls and combined visibility tests.
