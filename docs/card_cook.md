# Static surface cards

The native [surface card cooker](../examples/surface_cards.rs) captures stationary surfaces inside a world-space box. It writes one file containing a distance field, a card index and three material images. Lights can change after the bake. Rebuild when static geometry, visibility, actor transforms or captured materials change.

## Cook a level

Run from the Schwartz checkout with a cooked Lower Sector level and its matching [radiance table](../tools/bounce_cook.py). The cooker itself needs only Rust.

```sh
cargo run --release --example surface_cards --features radiance,surfaces,levels -- \
    stage.scw bounce.bin cards.bin
```

The default centre is `(-4, 6.75, 7)` metres. The grid has 160 × 80 × 160 cells at a pitch of 0.375 m, covering 60 × 30 × 60 m. For a smaller capture or a project with other world coordinates, supply the centre, pitch and dimensions explicitly. All triples use X, Y, Z order.

```sh
cargo run --release --example surface_cards --features radiance,surfaces,levels -- \
    stage.scw bounce.bin street.bin --center 0 3 2 --pitch 0.2 --dims 96 48 96
```

Supply `-` for the table when the level uses only built-in materials. A level with imported surface styles needs its own table in style-minus-32 order. Enable `terrain` for height fields or sculpted stages, `scans` for scanned rocks and `flora` for procedural trees. The `worlds` feature includes all three. Match the renderer's world features to reproduce its stage geometry and scatter.

Each axis allows 1–256 cells. Pitch can range from 0.01 to 256 m and each absolute centre coordinate must be at most 1,000,000 m. At most 524,288 occupied cells fit the card atlas. If a capture overflows, shrink the physical box or use fewer, coarser cells to cover it. An empty capture is an error.

Rust hosts can call `schwartz::radiance::cards::cook(&level, &maps, config)` on a decoded [Level](../src/level.rs). The cooker is excluded from WebAssembly builds. The scene and card file must share a coordinate system.

For low-luminance sources, add `--precise-emission` to the command or use `schwartz::radiance::cards::cook_precise_emission(&level, &maps, config)`. This option keeps the same file size, texture formats and RGB bytes. Older readers ignore the extra precision. The default still writes the original file byte for byte.

Use [layered cards](layered_cards.md) for a bounded second projection where two surfaces share a cell. Supply `--secondary-cards 15000` and include `layered_cards` in the renderer. The option combines with `--precise-emission`. A file with extra projections uses the SCCARDS2 header.

## Capture and limits

The cooker transforms original indexed triangles into world space, including inverse-transpose vertex normals. Hidden and glass actors, point lights, linked or moving objects and animated foliage stay out of the static capture. Procedural tree trunks remain. A visible `NO_SHADOW` surface can still reflect light.

Each triangle projects along its largest absolute face-normal component. The cooker clips it against half-cell squares and then against each depth slab it crosses. A sample uses the projected centre where covered and the clipped area's centroid for partial edges. UV derivatives select a mip from the same material proxies as the [live radiance grid](radiance.md). The sampler applies UV scale, tint, cutout rejection, metalness and emission. Built-in finishes and terrain use approximate colours. The table omits projected decals, normal maps, per-actor lightmaps, animated material changes and view-dependent effects.

By default each occupied cell keeps one 2 × 2 projection. At corners the projection with greatest covered area wins, with a bounded preference for emissive surfaces. Parallel layers use depth from their exposed side. Thin luminous strips in front of a panel contribute proportionally to their coverage even if they miss every sample centre. Several surfaces in a single cell, opposing faces of thin walls and tiny cutouts can still collapse into one hit. Reduce pitch around fine geometry when needed.

An exact separable squared Euclidean distance transform runs on occupied cell centres. Open or disconnected meshes work without any inside/outside classification. The stored distance rounds down to eighths of a cell and saturates at 31.875 cells. It measures **centre-to-centre distance**. A marcher sampling away from cell centres must allow for the distance from the query to the sampled centre and for a possible hit anywhere within the destination cell. The latter allowance is at most `sqrt(3)/2` cells. Use local traversal and card depth tests near surfaces.

## SCCARDS1 file layout

The 64-byte header uses little-endian fields. All reserved bytes and any unused image padding are zero.

| Offset | Type | Meaning |
| ---: | --- | --- |
| 0 | 8 bytes | ASCII `SCCARDS1` |
| 8 | 3 × u32 | Grid dimensions X, Y, Z |
| 20 | u32 | Active card count |
| 24 | 3 × f32 | Minimum world corner in metres |
| 36 | f32 | Cell pitch in metres |
| 40 | 24 bytes | Reserved |

Five tightly packed RGBA8 images follow immediately, in the order below. Let `V = X × Y × Z` and `R = ceil(count / 512)`. Pixel coordinates begin at zero in the first stored row.

| Image | Width × height | Stored channels |
| --- | --- | --- |
| Distance and ID | 2048 × ceil(V / 2048) | RGB is the little-endian 24-bit card ID, with 0 for empty. A is distance in eighths of a cell. |
| Card metadata | 512 × R | RGB is the cell coordinate XYZ. A gives projection axis K as 0 for X, 1 for Y or 2 for Z. |
| Diffuse and depth | 1024 × 2R | RGB is square root of linear diffuse reflectance. A is zero for a hole. Otherwise decode depth as `(A - 1) / 254`. |
| Normal and area | 1024 × 2R | RG is the octahedral world normal using the [frame shader](../shaders/frame.glsl) convention. B is projected coverage, 1–255 for a valid sample. A is reserved. |
| Emission | 1024 × 2R | RGB is `log2(1 + linear emission) / 8` with saturation. A is zero or an optional residual. |

The distance image uses linear index `x + X × (z + Z × y)`. For nonzero IDs, `i = ID - 1` selects metadata pixel `(i % 512, floor(i / 512))`. The three material images start that card at twice this pixel coordinate. The two tile axes increase along world axes `(K + 1) % 3` and `(K + 2) % 3`, regardless of normal sign. Sample centres are at 0.25 and 0.75 of a cell along each axis. Depth increases along positive K within the cell. Colour, normal and coverage channels are normalized bytes. Use raw bytes for ID, distance, metadata and depth.

### Optional emission precision

Each alpha byte from 1 through 250 selects an RGB correction. For `n = A - 1`, the digits for red, green and blue are `n % 5`, `floor(n / 5) % 5` and `floor(n / 25) % 5`. Each digit selects a correction in the table. Values are fractions of one **byte** step.

| Base RGB byte | A = 1…125 | A = 126…250 |
| --- | --- | --- |
| 0 | digit³ / 160 | digit³ / 640 |
| 1…255 | −0.4, −0.2, 0, 0.2, 0.4 | −0.3, −0.1, 0, 0.1, 0.3 |

Alpha zero and reserved values 251–255 contribute no correction. Decode each channel as `2 ** (min(255, code + correction) * 8 / 255) - 1`. The [cooker](../src/radiance/card_energy.rs) chooses the smallest absolute linear-light error per channel in each column, then the column with the lower total error. Both include the uncorrected value. The relight pass and [emitter guides](../src/render/cache/guides.rs) include these corrections.

For the Lower Sector capture with 197,171 cards, 5,100 texels contain nonzero emission before quantization. The original RGB retained 2,946. The correction retained 5,026, and reduced the summed absolute error from 7.93% to 1.37% of total RGB emission. Very faint sources can still round to zero. This measures the material data before lighting and display processing.

Run `node tests/card_range.mjs` to check all 256 alpha values on WebGPU and WebGL 2, including mixed colours, shadows and saturation. Run `node tests/transport_links.mjs --room --precise-emission --hardware` to compare ordinary and cached transfer on Lightwell.

## Lightwell lighting lab

Build the [test room](../examples/card_room.rs) and its [interactive page](../examples/card-room/pack.py) from a checkout with the Rust `wasm32-unknown-unknown` target and Python 3 installed.

```sh
python3 examples/card-room/pack.py dist/card-room/index.html --auto
```

Open the resulting file directly or copy it to a static host. It contains the engine, fonts, GPU checks and one capture for each exhibit. The build requests `card_occluders,card_guides,radiosity,reflections,taa,bloom`, adds `render_graph` for WebGPU, and disables the CPU radiance grid. Omit `--auto` to package WebGL 2 alone. Both exhibits use a 144 × 80 × 104 grid with 6.25 cm cells centred at `(0, 1.875, 0.875)` metres and built-in materials (`-` for the table).

**Mirror** starts with all eight emissive panels and the lamp behind the camera. The lamp illuminates the white disk behind you. The two matte walls and the mirror in front lie beyond its range.

- Select **Compare** and drag the divider. The left side shows the same camera with both cache contributions disabled. It should be black in the starting view.
- **See lights** turns towards the sources. Changing the centre lamp relights the existing cards. The amber and cyan panels stay on.
- **Diffuse** and **Reflection** isolate the two paths. Look for indirect colour on the matte walls and the off-camera source shapes in the circular mirror.
- Drag **Shutter** from 100% to 50%. The [moving partition](card_occluders.md) hides one bank of panels in the mirror and reduces the spill on the wall. Drag it to 0% to block all the light. The material atlas stays resident.

**Globe** shows a backlit [armillary sphere](../examples/card-room/armillary.rs). None of its five meshes emit light. Set **Extra bounces** to zero, one, two or four to change how many times the GPU [transfers diffuse light](radiosity.md) within the captured world before the screen gather. **Compare** keeps direct light and the surface cache active on both sides and disables extra transfers on the left. **Detail** turns towards the globe from one side. Both cameras are available as [matched comparisons](https://happycatkitten.github.io/Schwartz/#upgrades/13).

**Move lamp** sends the central lamp behind the globe on an eight-second loop. With WebGPU, toggle **Reuse hits** to see how [cached ray hits](transport_links.md) keep both transfers visible while it moves. **Reset lamp** returns to the fixed exhibit. [Play the split comparison](https://happycatkitten.github.io/Schwartz/#upgrades/16).

The [capture script](../examples/card-room/capture.mjs) records the shutter and both fixed globe cameras at 1920 × 1080. It waits for the requested world solve, then resets the temporal sequence and draws 48 equal-time frames on each side. The WebGPU motion capture instead draws 60 preceding poses on each side so the solver sees a continuous path.

```sh
node examples/card-room/capture.mjs dist/card-room/index.html dist/Upgrades webgpu
```

**GPU test** runs [11 render cases](../tests/card_room.mjs) in a separate 640 × 360 context on the active renderer with floating-point colour targets. It measures scene-linear RGB before tone mapping, checks that visible surfaces receive zero direct light, isolates the two paths, switches the lamp from red to blue with the panels disabled and verifies that the barrier blocks both. A colour change should relight once. Unchanged frames and mix changes should reuse the lighting. The interactive view does no HDR readback.

For browser automation, import `verifyCardRoom` from `tests/card_room.mjs` and call `await verifyCardRoom(sdk, {open, closed})`. Each room is an object containing `level` and `cards` as uncompressed `Uint8Array` values. The optional `setup(engine)` callback runs after the room is loaded. The page uses this hook to add the shutter to the closed test case. The test returns the device name, dimensions and per-case measurements, or throws on a failed check.

The [shutter comparison](https://happycatkitten.github.io/Schwartz/#upgrades/11) holds the opening at 50% in both frames. The first traces the open capture alone. The second intersects the moving box on the way to each captured light. Open [the same view](https://happycatkitten.github.io/Schwartz/#demo/lightwell/50) and drag the slider to experiment. With Playwright and a hardware Vulkan adapter, reproduce the two 1920 × 1080 frames using

```sh
node examples/card-room/capture.mjs dist/card-room/index.html dist/Upgrades webgpu
```

Replace `webgpu` with `webgl2` for the other renderer. The automatic build accepts `?opening=50&backend=webgl2` when opened directly.

## Validate

```sh
cargo test --lib --features radiance,surfaces,levels radiance::cards
cargo test --example card_room --features levels
```

The [tests](../src/radiance/cards/tests.rs) compare distances against exhaustive search and check all projection axes, alpha cutouts, nonuniform transforms, off-centre strips, boundary crossings, padding and IDs beyond 65,535.
