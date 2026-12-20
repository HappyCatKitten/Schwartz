# Moving lights over a local lightmap

[Try the night shot](https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/1/night). Pause by the truck and switch **Test light** between Off, Amber and Cyan. All 1,380 original actors stay in the scene. When you add the lamp, WebGPU enables tiled direct lighting and draws from all 33 sources. WebGL 2 retains its per-view ranking. The new lamp is a standard point actor with [`UNBAKED_LIGHT`](../../docs/local_lighting.md#lights-added-after-a-bake) enabled.

A complete local lightmap already holds the original lamps' diffuse contribution. In the previous path a lamp added after baking could reflect in the truck and the puddles yet fail to light the paint. The renderer now makes that decision for each light. A moving source can add diffuse light to a baked receiver without counting the other fixtures twice. This works in the standard ranked path and in WebGPU tiles. Authored sky-only receivers still get all direct lights.

## Three checks

**1. Colour at the truck.** Each pass uses the same fixed 960 × 540 camera and the Full night tier with exposure metering and temporal jitter disabled. The amber shot is 0.3 seconds into the tour and the cyan shot is at 2.9 seconds. We compare the same light with the flag clear and set, then move it 3 m, put it back and switch it off. A changed pixel has an absolute difference of at least eight codes in one RGB channel.

| Device path | Amber | Move amber | Cyan | Move cyan | Any difference on return or switch-off |
| --- | ---:| ---:| ---:| ---:| ---:|
| WebGPU | 24,953 | 105,692 | 45,078 | 131,465 | 0 |
| WebGL 2 | 24,912 | 105,752 | 45,087 | 131,494 | 0 |

Both launches on AMD RDNA 2 gave [the same results and PNG digests](lower-lamps.json). The return and off checks count **any** difference. The report also includes the camera coordinates, the count of 1,380 original actors, light positions and page digest. As a separate compatibility test we compared the previous and updated site with the lamp off. Street and Bridge matched on both APIs in Full daylight and Compact night.

**2. Separate diffuse, specular and emission.** A synthetic receiver isolates a point, a spot, a rectangular emitter and a shadowed panel in linear HDR. A second fixture checks that sorting preserves the flag. Black and warm irradiance maps cross with a zero and nonzero emission coating. At two samples on the receiver, we subtract the maps and coatings in both orders. The worst residual across three builds and two APIs was 0.001465 in the red channel, below the 0.002 tolerance. The [HDR report](lamp-energy.json) contains the actual sample pairs, including the point-only build.

**3. Keep indirect light.** In the real night scene, a separate 640 × 360 camera faces away from the test lamp. Its entire influence sphere sits behind the camera plane. Disabling world lighting prevents any direct signal reaching the visible pixels. With world lighting enabled, 660 pixels on each backend change by more than 0.001 in at least one linear colour channel. A 3.4 m move changes 526 on WebGPU and 523 on WebGL 2. Changing only the new flag leaves every bounced sample unchanged. Turning the source off restores the original lighting buffer exactly. This test isolates the bounced signal. It does not measure the solver’s absolute accuracy.

## Reproduce

Use the [browser test environment](../../tests/showcase/README.md) with a hardware adapter. Use a fresh output directory and a hosted Lower Sector build with its 14 matching chunks. The script runs the local copy through Playwright routing. It needs no external requests.

```sh
node tests/unbaked_lights.mjs --hardware --point-only
node tests/unbaked_lights.mjs --hardware
node tests/unbaked_lights.mjs --hardware --tiled
node benchmarks/Lighting/lamps.mjs dist/site/scenes/lower-sector dist/first
node benchmarks/Lighting/lamps.mjs dist/site/scenes/lower-sector dist/second
cmp dist/first/lower-lamps.json dist/second/lower-lamps.json
```
