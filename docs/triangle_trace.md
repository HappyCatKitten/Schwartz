# Triangle queries and off-screen visibility

[Play Eclipse](https://happycatkitten.github.io/Schwartz/#demo/eclipse) · [Compare the mirror](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/eclipse) · [Query tests](../benchmarks/Trace/REPORT.md) · [Lighting tests](../benchmarks/Trace/eclipse.md)

Use this path when thin geometry disappears in a coarse surface capture, or when gameplay needs a batch of closest-hit queries. The Rust builder accepts ordinary triangles from any model. The same compact hierarchy runs in a WebGPU compute pass, in secondary lighting shaders, and in the CPU fallback. Models are supplied explicitly. Loading a scene alone does not opt all meshes into tracing.

## Choose a module

| Need | Include | Behavior |
| --- | --- | --- |
| Native CPU queries | `ray_mesh` | `schwartz::ray_mesh::build` and `trace`, no renderer dependency |
| Browser queries | `triangle_trace` | WebGPU compute or Rust compiled to WebAssembly on WebGL 2 |
| More accurate off-camera lighting | `triangle_trace,surface_cache` | WebGPU combines exact contacts with captured surfaces |
| Include mirror rays | Add `reflections` | The off-camera pass uses the same hierarchy for glossy surfaces |
| Cheap lighting at a distance | `surface_cache` or `radiance` | Captured patches or the regular light field work without a triangle buffer |

```sh
python3 build.py --compact --modules triangle_trace --sdk dist/query.mjs --sdk-only
```

```js
import {createEngine} from "./dist/query.mjs";
const engine = await createEngine(document.querySelector("canvas"), 0, {backend: "auto"});
const records = new Float32Array([
  -1, -1, 2, 15,   1, -1, 2, 308,   0, 1, 2, 4,   0.6, 0.3, 0.1, 0
]);
const stats = engine.setTraceGeometry(records);
const hits = await engine.traceRays(new Float32Array([0, 0, 0, 0, 0, 0, 1, 20]));
console.log(stats.backend, hits[0], hits[7], hits[8]); // distance 2, owner 15, face 308
engine.setTraceGeometry(null);
engine.dispose();
```

## Input contract

Supply a `Float32Array` of up to 524,288 independent triangles, with 16 words per triangle.

| Words | Meaning |
| --- | --- |
| 0–3 | A.xyz in world space, owner ID |
| 4–7 | B.xyz, face ID |
| 8–11 | C.xyz, material ID |
| 12–15 | Linear RGB reflectance in [0, 1], emission multiplier in [0, 65504] |

IDs are nonnegative integers through 16,777,215. Positions must be finite within ±1,000,000 world units. The hierarchy discards zero-area faces and handles either winding. Invalid records reject the whole replacement. `traceStats()` reports execution backend, source and retained counts, node count and packed bytes. The buffer starts with a 16-byte header. Each node costs 32 bytes and each retained triangle 64 bytes. Temporary storage, CPU allocations and readback are separate.

A query takes up to 131,072 rays. Each ray has eight Float32 values `[origin.xyz, minT, direction.xyz, maxT]`. Use finite values, a direction longer than 1e-8, and `0 <= minT < maxT`. Both ends are inclusive. The return value is a new array with twelve Float32 values per ray.

| Words | Meaning |
| --- | --- |
| 0–3 | Parameter t, B weight, C weight and the triangle index within the reordered hierarchy |
| 4–7 | Unit normal in source winding order, owner ID |
| 8–11 | Face ID, material ID, visited nodes and tested triangles |

The intersection is `origin + direction * t`. Normalize the direction if t should measure metres. On a miss the index is −1 and all values apart from the traversal counters are zero. Equal depths keep the first triangle in traversal order. Use the supplied IDs across builds because hierarchy order can change. Edits after a query starts cannot change that query’s input. Clear with `null`. A successful level change also clears the table.

## Lighting integration

Bake ordinary static surfaces into the [surface cache](surface_cache.md). Supply critical geometry to `setTraceGeometry` in the same coordinate system. Exclude these pieces from the lighting capture so an earlier coarse proxy cannot conceal a fine opening. Leave their drawable triangles in the level. The [Eclipse example](../examples/eclipse.rs) shows how the two representations come from one mesh.

On WebGPU the shader bounds the existing patch march by the closest mesh or box contact. On a miss the patch march keeps its original distance budget. On a triangle it uses winding, linear colour, emission, direct visibility and the existing sky term. Rays start 0.4 mm off the receiver with a 0.2 mm near cutoff. The same geometry blocks light on captured patches. The per-frame GPU path has no query readback. A table replacement invalidates the affected shader bindings, illumination, transport and temporal history. The static transport-link format cannot represent triangle hits and is suspended with a live overlay.

The browser CPU fallback supports explicit queries only. WebGL 2 lighting continues to use the ordinary surface cache. For compatible visuals keep an alternate full capture available, as in Eclipse. This first overlay handles opaque surfaces with one uniform colour and glow per triangle. It has no texture lookup, alpha test or per-pixel roughness at the secondary contact. Sub-millimetre gaps, extreme coordinate ranges and nearly edge-on intersections can expose Float32 limits. A hit can still appear jagged in the half-resolution reflection buffer. These tests establish accuracy for the measured fixtures on one GPU.

## Run the scene locally

```sh
python3 examples/showcase/eclipse/build.py --out dist/Eclipse.html
node tests/showcase/eclipse_viewer.mjs dist/Eclipse.html
```

The builder uses a hardware WebGPU browser for [two measured captures](../benchmarks/Trace/eclipse.md), then embeds them in the standalone file for unsupported browsers. The tour omits the external lamp, receiver and two-triangle baffle used to test shadows outside the measured camera. Drag to move, scroll to zoom, press **1** or **2** to pin the camera and switch the reflection method. **R** resets the camera and **Space** runs the tour. A paused view uses a higher render resolution. The fixed measurement frames in the comparison page always use the same resolution on both sides.
