# Material graphs

Paint a custom mesh with a small JSON graph. Schwartz validates it at build time and writes only the selected surface branches into the GLSL and WGSL geometry shaders. This works with WebGL 2, native OpenGL and WebGPU, including the WebGPU visibility buffer.

## Try Dynamo

The [Dynamo example](../examples/dynamo.rs) builds a cutaway generator with a dark enamel casing, copper windings, brushed nickel, ceramic shrouds, luminous slots and a striped safety plate. The [six finishes](../examples/materials/dynamo.json) are procedural. The graph adds no texture files, samplers, render targets, vertex attributes or draw calls.

```sh
cargo run --release --example dynamo --features levels -- dist/dynamo
python3 build.py --compact --level dist/dynamo/dynamo.scw \
  --modules webgpu,shadows,indirect,reflections,bloom,taa \
  --materials examples/materials/dynamo.json \
  --out dist/Dynamo.html --native dist/dynamo-player --report dist/dynamo.json
```

Omit `--native dist/dynamo-player` for the browser alone. Try `--materials examples/materials/lean.json` for just the warning paint. Omit `--materials` to see the vertex colours alone. To apply one graph to multiple levels, bake it into an SDK using `--sdk-only --sdk dist/player.mjs`.

The same option fits under `[game]` in a [manifest](modules.md). Paths there resolve relative to the manifest. A command-line `--materials` overrides that path. No Cargo feature is needed. A bare Cargo build keeps the original shaders.

```toml
[game]
title = "Dynamo"
level = "dynamo.scw"
materials = "dynamo.json"

[engine]
modules = ["webgpu", "shadows", "indirect", "reflections"]
```

## Assign a finish

Use an integer style **16 through 31** on all vertices of each triangle. Supply a sensible fallback sRGB colour in the mesh. Split vertices along style boundaries so each triangle has exactly one ID. A single mesh can contain multiple styles.

```rust
use schwartz::{math::v, mesh::{Finish, Mesh}};

fn safety_plate() -> Mesh {
    let mut m = Mesh::default();
    let hazard = Finish(v(0.98, 0.62, 0.12), 21.);
    m.cuboid(v(0., 0., 0.), v(3.4, 0.12, 0.022), hazard);
    m
}
```

The style selects a whole branch in the geometry pass. A graph may write any subset of the outputs. Omitted outputs retain the incoming actor and vertex values, with full ambient visibility and an unchanged normal. Existing built-in styles, landscape and foliage tags, stellar finishes 1–15 and imported material slots from 32 upward keep their existing behavior. Unassigned positive styles follow the ordinary shader, which can include procedural wear with `textures`.

## Author a graph

The [small example](../examples/materials/lean.json) projects ten repetitions along U and skews each stripe by 0.65 of a period along V. From far away the paint converges to an even mix instead of alternating between bright and dark pixels.

```json
{
  "version": 1,
  "nodes": {
    "axis": ["dot", "uv", [10, 0.65]],
    "band": ["stripe", "axis", 0.5],
    "paint": ["mix", [0.066, 0.064, 0.056], [1, 0.555, 0.05], "band"]
  },
  "styles": {
    "21": {"base": "paint", "roughness": 0.43}
  }
}
```

Each named node contains one operation, a literal or a reference. Arguments and style outputs accept literals or references. Give intermediate operations their own names. A number is a scalar. Two or three numbers in an array form a vector. A string refers to a named node or a built-in input. Use `"world.xz"`, `"uv.y"` or `"uv.xyy"` to select or repeat vector components. Nodes may reference a later declaration. They must form an acyclic graph.

Use 1–40 ASCII letters, digits or underscores for names, starting with a letter. Names are case-sensitive. Built-in inputs are reserved. Keep each file at most 64 KiB of UTF-8 JSON with up to 192 declarations and dependency chains up to 64 nodes. Each expanded shader branch set has a 128 KiB limit including the derivative setup. If expanding a branch exceeds the limit, the diagnostic identifies its style and named outputs. Literals must be zero or finite numbers with magnitude between 1e-20 and 65504. Duplicate keys, malformed values, invalid names, unknown operations, cycles and type errors fail the build, including in unused declarations. Author text is never interpolated into shader code.

### Inputs and outputs

| Name | Type and units | Access |
| --- | --- | --- |
| `uv` | vec2 mesh coordinates, may tile beyond 0–1 | input |
| `world` | vec3 world position in metres | input |
| `normal` | vec3 unit world-space surface normal | input |
| `vertex`, `tint` | vec3 vertex colour and actor tint, both sRGB | input |
| `base` | vec3 sRGB colour, initially vertex × tint | both |
| `roughness` | scalar perceptual roughness | both |
| `metallic` | scalar metallic fraction | both |
| `emission` | scalar linear multiplier for the decoded base colour | both |
| `ao` | scalar ambient visibility, 1 fully open | output |
| `height` | scalar surface relief in metres | output |
| `coat`, `coatRoughness`, `wetness` | scalar film coverage, roughness and water coverage | output |
| `anisotropy`, `direction` | signed stretch and orientation in half turns | output |
| `detailNormal` | vec2 signed tangent slopes | output |
| `dirt`, `dirtColor` | scalar coverage and vec3 sRGB pigment | output |

The last four rows opt a graph into [layered surfaces](material_layers.md), including the optional fourth attachment. Graphs that only use the original outputs retain the original renderer.

Each input reads the original value regardless of output order. Colour, metallic and ambient visibility outputs clamp to 0–1. Roughness is stored in 0.045–1. Emission clamps to 0–255 before logarithmic encoding in the existing G-buffer. For a physically meaningful colour mix, use `linear` on both endpoints, then `mix`, then `srgb` before assigning `base`. A direct mix of sRGB values matches the numbers of authored paint swatches.

### Operations

Use the operation name as the first array item followed by its arguments.

| Operation | Arguments and result |
| --- | --- |
| `add`, `sub`, `mul`, `min`, `max` | Two matching values or a vector and a scalar. Scalar arguments broadcast. |
| `div` | A value and a nonzero constant scalar denominator. |
| `sin`, `abs`, `fract`, `floor`, `saturate` | One value, componentwise. Sine uses radians. Saturate clamps to 0–1. |
| `dot`, `length` | Two matching vectors or one vector, respectively. Return a scalar. |
| `vec2`, `vec3` | Two or three scalar components. |
| `mix` | Two same-type endpoints and a scalar weight. Weights outside 0–1 extrapolate. |
| `heightBlend` | Mask, substrate height, top height and contrast. All four scalar inputs clamp to 0–1. Returns coverage biased toward the higher surface. |
| `smoothstep` | Two distinct increasing constant scalar edges and a value. Smooth transition from 0 to 1 per component. |
| `linear`, `srgb` | A vec3 colour. Use the engine's polynomial approximation to decode sRGB or the piecewise sRGB transfer to encode linear RGB. Inputs clamp to 0–1. |
| `stripe` | Scalar coordinate in cycles and constant duty fraction in 0–1. Returns the bright fraction of a projected pixel interval. |
| `noise` | Vec2 coordinates in lattice cells. Smooth value noise fades toward 0.5 as the footprint grows. |
| `width` | One value. Returns the sum of absolute horizontal and vertical forward differences per component. |

A constant argument may reference a named literal. Basic arithmetic, dot, length and mix guard against extreme intermediate values by clamping to ±1,000,000. For sharply varying patterns keep coordinates near their local origin to retain float precision. Prefer UVs on moving objects. World-space patterns stay fixed while objects move through them.

### Filtering and performance

Filtering, `detailNormal` and `height` use explicit pixel offsets of the mesh UVs and world position. Their varying inputs must come from `uv` or `world`. Actor constants such as `tint` are fine. Expressions derived from `normal`, `base` or `vertex` are rejected on these paths because those inputs lack portable gradients in the visibility resolve. Filter periodic patterns before taking `fract` to avoid jumps at seams.

The compiler reuses named subexpressions within each style. Only filtered and relief branches resample their varying inputs at adjacent positions. A stripe integrates its duty exactly when the projected width reaches one period. Height turns a local slope into a perturbed normal with a maximum tangent slope of two. It leaves geometry, silhouette, depth and shadow casters unchanged. Keep relief subtle. Deep stacks of filtered nodes and many styles visible in one wave can be expensive.

Graphs currently describe opaque mesh finishes. They do not add alpha tests, texture lookups, animation inputs or new lighting lobes. Dedicated capture and offline baking paths that only read mesh colours and actor properties still see those fallback values. Use ordinary light actors or the appropriate GI system to illuminate other objects.

## Verify the build

`--plan`, `--explain` and `--report` include material information. The JSON report lists the styles, declared and reachable node counts, emitted source sizes and a digest over both shaders. The digest participates in the build cache. `--skip-build` can reuse a previous result for the same generated graph. A graph edit that changes the shader needs a fresh build. Unused declarations and the graph compiler never ship to the player. Builds without a graph carry no generated material code.

```sh
python3 tests/material_graph.py --build
node tests/material_graph.mjs
node tests/material_graph.mjs --hardware --extended
```

The browser tests use Playwright and Chromium. Set `SCHWARTZ_PLAYWRIGHT` to a Playwright module entry point or `CHROME_BIN` to a browser executable if needed. The test reads the three G-buffer attachments on a 24-swatch mesh. It checks colour, roughness, metallic, ambient visibility, emissive gain, packed actor IDs and normals across WebGL 2 and WebGPU. It also checks minification, oblique projection and the visibility resolve. The extended run adds imported materials, canopy, texture streaming, stellar shading, finishes, coatings, weather and area lights.

## Interactive comparison

Open the [Dynamo film](../examples/materials/pack.py) offline after packing it to a single HTML file.

```sh
python3 examples/materials/pack.py dist/Dynamo.html
node tests/dynamo_web.mjs dist/Dynamo.html
node tests/dynamo_web.mjs dist/Dynamo.html --hardware --save=dist/dynamo-frames
```

The camera makes four eight-second moves around the assembly, windings, manifold and baseplate. Press **A** for vertex colours or **B** for graph finishes. Each change pauses at exactly the current pose. Use **1–4** or the arrow keys to select a camera, **Space** to play or pause and **F** for full screen. Playback starts paused when the browser requests reduced motion.

The comparison packer adds a `mix` node to each output of the six authored styles. Its selector is the generator's spare red tint channel, set to either zero or one. Both endpoints share the mesh, actor transforms, light rig, quality settings and camera. This tests appearance. Both endpoints still contain the graph shader, so measure execution cost using independent builds with and without `--materials`.

Use `?view=2&finish=base&paused` for a still. Views are numbered 1–4. The default finish is `graph`. Choose `backend=webgpu` or `backend=webgl2` to force a renderer. The automatic path prefers WebGPU with a WebGL 2 fallback. With `?capture`, the player suppresses controls and animation scheduling. Call `film.seek(seconds)`, `film.setFinish("graph")` and `film.draw()` to advance a still. The test saves both finishes at every view in 1920 × 1080 after 24 settled frames. It reads the swapchain before presentation. The WebGL 2 check revisits all four camera poses at 384 × 216 and checks both finishes. Saved full-resolution comparisons use WebGPU.
