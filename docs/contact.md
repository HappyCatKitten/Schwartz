# Contact shading

Enable `contact_shadows` to anchor moving props, tyres and feet. The module
works on WebGPU and WebGL 2. It also supplies GLSL for native OpenGL. The
included measurements exercise the two browser backends.

## Author a support

Mark an actor with `scene::CONTACT_SHADOW` for a footprint from its transformed
mesh bounds. Add `scene::ROLLER` for a wheel spinning about its local X axis.
The radius comes from the two radial axes, so turning a tyre through 45 degrees
does not inflate its contact area. Meshes with shadow casting disabled are
excluded.

For animated feet, supply the sole pose after animation and before drawing.
In Rust use `Engine::set_contact_patches` with
`schwartz::render::contact::ContactPatch`. In a browser the equivalent is

```js
engine.setContactPatches([
    { point: [x, soleHeight, z], halfSize: [0.13, 0.25],
      yaw: heading, feather: 0.052, strength: 0.88, roundness: 0.68 }
])
engine.draw(dt)
console.log(engine.contactStats())
```

The position is the world-space centre of the bottom face in metres, with Y
up. Positive yaw rotates local X towards world +Z in radians. Half sizes are
local X and Z distances in [0.005, 12] metres. Feather accepts [0.005, 2]
metres. Strength and roundness each accept [0, 1]. Browser defaults are zero
yaw, 4 cm feather, 0.86 strength and zero roundness. Supply finite numbers
and keep each coordinate within ±1,000,000. Rebase large-world positions
before submission. Match the actor and camera coordinate system.

Each call replaces the previous explicit set, up to 64 poses. Invalid input
preserves the previous set. An empty set or a new scene clears it. Marked
actors remain independent. Call `setContactShadows(false)` to disable both
paths. `setContactMode("legacy")` switches to the earlier final-colour
multiply for a comparison. `"integrated"` is the default.

## Combining the light terms

1. Rust tests distance and a conservative frustum bound, keeps the eight
   nearest supports and uploads three vectors per support in the existing
   frame uniform. Visibility fades from 24 to 45 metres. The counters
   `marked` and `submitted` count eligible actors and supplied poses.
   `rejected`, `distant`, `offscreen`, `overflow` and `active` describe the
   last view's selection. An active record may cover no visible pixels.
2. On each upward-facing opaque receiver the shader estimates the strongest
   obstruction from rounded support rectangles. The signed edge distance
   controls softness. Solid angle and height attenuate a lifted sole and
   the effect ends between 3.5 and 19 cm, depending on support width.
   Overlapping estimates use the strongest one, so two copies of a sole
   cannot darken the floor twice.
3. For the sun and point or spot lights, project a short ray against that
   edge and keep the smaller visible fraction from the support and existing
   shadow. Rectangular lights use their separate atlas path. For environment
   light, first evaluate [horizon visibility and bent normals](horizon_ao.md).
   Apply only the additional diffuse and roughness-dependent specular loss
   beyond the material, baked and horizon visibility already present.
   Screen-space reflection replacement uses the same specular estimate.
4. In the standard SSAO path, apply only the remaining deficit against
   contact visibility. Screen-space diffuse bounce receives the contact
   fraction once. Thin foliage keeps its transmission, and the integrated
   path avoids a final shadow multiply over emissions, wet film and glass.

This is a short-range geometric approximation. It assumes near-horizontal
support, bounds the penumbra, and uses one dominant edge per receiver. At
crowded contacts an eighth-place tie can change the selected set. It cannot
recover arbitrary mesh silhouettes or replace full light shadow maps.
There is no extra contact render target, history or full-screen pass.

## Reproduce both paired captures

With a hardware-enabled Chromium build, Node, Playwright and the repository's
Rust and WebAssembly prerequisites, run from the project root. If needed, set
`CHROME_BIN` to the browser executable and `SCHWARTZ_PLAYWRIGHT` to the
Playwright module path.

```sh
cargo test --lib --features contact_shadows
out=$(mktemp -d)
cargo run --example contact_rig --features levels -- "$out/rig.scw"
cargo run --example slipstream --features levels -- "$out/slipstream.scw" --night
modules=webgpu,levels,shadows,contact_shadows,horizon_ao,radiance,canopy,reflections,transmission,finishes,coatings,skies,bloom,taa
python3 build.py --sdk-only --compact --modules "$modules" --sdk "$out/sdk.mjs"
node tests/showcase/contact_rig.mjs "$out" "$out/base"
python3 build.py --sdk-only --compact --modules "$modules,local_shadows,stable_sun,tiled_lights,rect_lights" --sdk "$out/sdk.mjs"
node tests/showcase/contact_rig.mjs "$out" "$out/combined"
```

The workshop contains two mechanical feet, a loose wheel, a portable case
and three backlights. The second level uses the existing Slipstream car with
its own marked actors. Both comparisons use fixed 960 × 540 cameras,
full-resolution horizon AO and radiance. Each captures the same geometry
under disabled, legacy and integrated settings. The saved before and after
PNGs are the legacy and integrated WebGPU readbacks. The JSON includes SHA-256
of the SDK and scene bytes, plus each uncompressed RGBA8 frame. The control
reuses current pose selection and the old shading formula.

The diagnostic views run at 512 × 288. General differences count pixels whose
largest absolute RGB channel change exceeds one byte value. A support pixel
must darken by more than two. Rays through pixel centres intersect the floor
and measure distance outside the projected support. The test requires more
than ten such pixels per family, at least one within 3 cm of the support,
and over 90% within 17 cm. This checks for a gap or distant halo on the
fixture. The 17-frame camera turn runs at 1/60 s per step with TAA and
uninterrupted history within each arm.

## Measured on AMD RDNA 2

The [base run](../benchmarks/Lighting/contact.json) and the
[combined run](../benchmarks/Lighting/contact-combined.json) use the same
levels and camera paths. Both ran on Schwartz
`42f773a` with the contact changes, a mutable canopy material and an
initialisation guard for WebGPU surface cleanup. In the combined workshop,
two of three point lights occupied 12 local shadow pages and the stable sun cache was active. A third point light
exceeded the 16-page budget. It still received the short contact test.

The first three counts measure darkened ground pixels with each family
enabled separately. For every family, the nearest measured gap was zero and
over 98% of affected pixels stayed within 17 cm. The last three counts show
unwanted changes under the legacy control. The integrated path reduced each
of these counts to **zero** on both APIs.

| Build | API | Feet | Tyre | Case | Duplicate | 12 cm lift | Leaf |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Base | WebGPU | 138 | 587 | 294 | 2,465 | 3,390 | 4,305 |
| Base | WebGL 2 | 139 | 589 | 294 | 2,467 | 3,398 | 4,305 |
| With local and sun pages | WebGPU | 136 | 503 | 36 | 2,466 | 3,399 | 4,302 |
| With local and sun pages | WebGL 2 | 137 | 502 | 35 | 2,465 | 3,403 | 4,302 |

The stride moves the visible foot and its anchor together. Each pose has a
settle frame and a repeated identical control to expose frame-to-frame
variation. Repeated controls matched exactly in both published runs. During
development, one WebGL 2 pixel varied by two RGB code values on a repeated
control. With the anchor 12 or 19 cm high, the integrated result matched
the published control exactly. The planted foot returned to its original
changed-pixel count. During the turn, contact and disabled readbacks matched byte for byte
from 1.28 radians through the end. The conservative bound left the frustum
later, at 1.65 radians. These checks cover one fixture and one separate car
scene. They do not measure performance or establish parity with another
renderer.
