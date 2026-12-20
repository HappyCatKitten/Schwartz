# Glass and transmission

Enable `transmission` for the forward glass pass in WebGPU, WebGL 2 or desktop OpenGL. Add [local reflection maps](reflections.md#local-hdr-reflection-maps) to show nearby buildings at grazing angles. The glass pass can run by itself with sky and direct lighting. Load [Lower Sector](https://happycatkitten.github.io/Schwartz/#upgrades/5) and use **R** to compare glass with the original opaque material.

## Make a pane

Use the [named actor API](actors.md) or set the `GLASS` flag on a box or a regular custom mesh. Distances in the geometry are metres. The optical thickness is in millimetres.

```js
const windowId = scene.add("glass", {
    position: [0, 1.6, -3],
    size: [2.4, 1.8, 0.006],
    material: {
        color: [0.65, 0.88, 0.96],
        roughness: 0.1,
        opacity: 0.4,
        ior: 1.52,
        thicknessMm: 6
    }
});
```

The linear tint at 5 mm interpolates from clear to the supplied sRGB colour using `opacity`. A value of zero removes tint but keeps the Fresnel reflection. Set the index of refraction to 1 for an optically matched surface with no reflection or displacement. The physical path length controls attenuation at other thicknesses and angles. Roughness increases refraction blur and broadens reflected highlights.

The serialized level keeps the existing 32-float actor record. Bit 1024 selects the glass path. The surface colour and roughness keep their familiar meanings. For these actors only, the metalness field stores opacity, the emission field stores the index of refraction (1–2.5), and range stores thickness (0.05–500 mm). The renderer excludes these actors from the emitter list, opaque depth, occluders, shadow maps and solid radiance cells. The glass flag has no effect on physical collision. The optional module gives the mesh a separate forward draw. A build without it retains an opaque surface and suppresses unintended emission.

## Rendering and limits

Each visible pane samples a snapshot of the scene after lighting, fog and opaque reflections. A depth test rejects objects in front of the pane and a separate depth attachment keeps the front surface of a shell. The shader traces the ray through parallel interfaces, computes unpolarized Fresnel reflectance and sums internal returns with Beer–Lambert absorption. Screen-space samples are checked against the foreground before filtering. The result carries the pane's distance into temporal reconstruction.

A projected box test groups non-overlapping panes into the same snapshot. The renderer processes up to four groups back to front, combining any deeper layers with a depth test. Intersecting geometry and complex nested materials can stress the centre-depth ordering. Curved meshes approximate a local parallel slab. Refraction can only see the recorded background and falls back to the unshifted sample when an offset would reach the foreground or leave the screen. The pass does not trace caustics or cast tinted shadows. Rectangular lights use an angular highlight approximation on glass.

The six imported Lower Sector panes retain their 5.508 mm thickness, 0.6 opacity, 0.22 roughness, 1.52 index of refraction and original tint. The [daytime lightmap](../examples/showcase/bake/lower/README.md) lets sunlight into the rooms. The lamp test and glass toggle share one copy of the scene actors.

## Verification

Run the following checks using the [browser test environment](../tests/showcase/README.md).

```sh
cargo test --lib --features transmission
node tests/glass_gpu.mjs
node tests/transmission_host.mjs
node tests/transmission_webgpu.mjs
node tests/transmission_webgpu.mjs --hardware
```

The GPU test checks Snell displacement, energy, angular response, foreground rejection and depth. The WebGPU test checks HDR snapshots, overlapping layers, foreground depth, resizing and resource reuse on SwiftShader or a hardware adapter. The Rust suite exercises culling, sorting, batching, actor validation and emitter selection.
