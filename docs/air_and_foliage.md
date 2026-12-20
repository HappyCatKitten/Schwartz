# Foliage and atmosphere

[Compare the scenes](https://happycatkitten.github.io/Schwartz/#upgrades/8) or press **R** in Namaqualand and Smuggler’s Cove. The player pauses while you switch Leaf transmission, Wind and Aerial perspective. Close the controls to watch the movement. Both modules are optional on the WebGL 2 and native GL paths.

## Imported plants

Choose `canopy` for imported landscape vegetation. The converter reads the original cutout and transmission textures. It distinguishes a masked sail from a leaf, and marks the flower regions separately when a single sheet contains both leaves and petals.

```js
engine.setCanopy({transmission: .94, motion: 1, speed: .82, edge: .9})
```

All four multipliers default to 1 and accept 0 through 3. Turn off movement with `motion: 0` or disable the whole effect with `setCanopy(null)`. The Rust equivalent is `engine.set_canopy(Some([transmission, motion, speed, edge]))`.

* Material flags 128 and 256 mark leaves and flowers. Bit 512 selects a packed scalar translucency map. Other marked leaves use RGB transmission. These flags are independent of cutout and sidedness.
* The cooker measures what fraction of a texture survives the alpha cutoff and calibrates the reduced levels for each resolution. The loader applies that correction while building the mip chain. The shader spreads the cutoff over a narrow band near leaf edges. The shadow pass uses a stable pattern.
* A shared gust moves neighbouring plants. The existing per-vertex bend weights keep their roots anchored. The same deformation is used in the camera and shadow passes.
* The renderer uses the free colour channels on dynamic, unbaked surfaces to carry transmission to deferred lighting. Sun direction, leaf orientation and the transmission map control the backlight. This models a thin sheet. It does not simulate scattering inside the entire plant.

Across the two quality tiers, GPU readbacks covered 208 reduced levels on 16 plant atlases. Mean absolute coverage error at the source cutoff fell from 4.39 to 0.03 percentage points. This measures the fraction of bilinearly sampled texels passing the cutoff. Shadows, colour and silhouette quality require separate checks.

## Light in the atmosphere

Choose `aerial` to add molecular and aerosol scattering to `volumetrics`. The example uses the density, haze, mist and sun-shaft settings already present in the scene.

```js
engine.setAerial({
    strength: .88, aerosol: 1.15, anisotropy: .71, height: 29,
    wind: [.41, .2], turbulence: .49, shadows: 1
})
```

| Control | Default | Meaning |
| --- | ---: | --- |
| `strength` | 1 | Optical density multiplier, 0 to 3 |
| `aerosol` | 1 | Particle concentration, 0 to 3 |
| `anisotropy` | 0.7 | Forward scattering, 0 to 0.95 |
| `height` | 60 | Aerosol scale height in metres, 1 to 5,000 |
| `wind` | [0.2, 0.1] | X and Z drift in metres per second, −20 to 20 |
| `turbulence` | 0.45 | Local density variation, 0 to 3 |
| `shadows` | 0.8 | Shadow contrast in the air, 0 to 3 |

The Rust call is `engine.set_aerial(Some([strength, aerosol, anisotropy, height, wind_x, wind_z, turbulence, shadows]))`. Pass `None` in Rust or `null` in JavaScript to restore the previous fog response.

At quarter width and height, 12 or 24 samples per ray measure how much of each layer sees the sun. The pass uses the shadow maps, a drifting density field and front-to-back attenuation. At display composition, four neighbouring measurements are weighted by distance to avoid bleeding across silhouettes. The shader integrates exponential columns at the true surface depth, applies wavelength-dependent Beer–Lambert attenuation, then adds a Rayleigh phase, two Henyey–Greenstein lobes and diffuse sky light. The sky photograph already contains distant haze, so the extra layer ends at a local horizon. Multiple scattering is approximated. Weather, sky and camera settings remain artistic controls.

## Verification

Run the following checks with the [browser environment](../tests/showcase/README.md).

```sh
python3 tests/plant_cook.py
node tests/plant_mips.mjs --vulkan
node tests/air_column.mjs --hardware
node tests/aerial_host.mjs --hardware
```

The air tests compare attenuation with a closed-form horizontal column, check a 6 m to 180 m depth step, move the wind, and disable the module. Both HDR and RGBA8 are covered.
