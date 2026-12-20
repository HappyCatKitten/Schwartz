# Unreal material translation

The editor import reads expressions and effective material instance overrides
through Unreal's Python API. It visits only connected material inputs. Direct
texture references and literal factors stay editable. Suitable static expressions
become ordinary glTF texture references. This runs on the CPU with NullRHI and
uses only the editor's standard Python installation.

## Trace a material

Use `meshes[key].materials[slot]` in `scene.json` as a key into both
`materials` and `materialSources`. The latter records the source asset, immediate
`parent`, base graph `root` and the nearest inherited `overrides` by name under
`scalar`, `vector` and `texture`. Parameter maps include explicit overrides, so
unmodified defaults remain in the original graph. Each translated property has
a source `node`, `status`, `reason`, output `images` relative to the glTF folder
and original `textures` by asset path. An invalid override is omitted and
listed under `invalidOverrides` with its cause. Cyclic instance chains and
chains longer than 64 instances receive explicit warnings.

For projectors, look up the same material key in `decalMaterials` and
`decalMaterialSources`. The latter uses the same property records. A projector
can keep a direct opacity input and report an unsupported normal independently.
A multi-texture projector reduced to a single image lists all its source
textures and marks that property as approximate.

| Status | Meaning |
| --- | --- |
| `direct` | References the source image, with factors or a supported second sample. |
| `constant` | A literal or folded graph sets a value. |
| `runtime` | A supported dynamic path such as the positive half-wave 1 Hz emitter runs in Schwartz. |
| `baked` | The editor evaluated a static input to RGBA8 and recorded the image dimensions. |
| `approximate` | A fallback affects the output. Check the reason. |
| `dynamic` | An unsupported input needs time, camera, world, vertex or instance data. |
| `unsupported` | The graph, image or sampling operation cannot be evaluated safely. |

The last three states produce warnings. Inspect these before accepting a
conversion. A direct reference describes the exported expression only.
Runtime texture filtering, lighting, compression and UV sharing can still
change the result. Conflicting UV transforms are marked as approximate when
the runtime uses the first texture's mapping. Unconnected properties have no
coverage claim. Re-exporting the original material rebuilds its output. Each
generated PNG has a deterministic asset and channel name. Its `textureSources`
entry includes the bake kind, source asset paths and a SHA-256 digest.

## Static evaluation

The reader supports scalar and vector constants and parameters, 2D textures,
texture objects and parameters, UV0 and UV1 with affine scale and offset,
component masks, append, normalization, saturation, one-minus, interpolation,
addition, subtraction, multiplication and division. It folds constants and
keeps shared subexpressions. It preserves compatible two-sample base products,
packed roughness and metallic inputs, direct normals and the existing glTF
Interchange path. The original decals, glass and 1 Hz special cases remain.

For static bakes the editor exports temporary uncompressed TGA pixels and
deletes the temporary file. The evaluator decodes sRGB colour, filters with
bilinear repeat, evaluates in linear space and restores sRGB only for colour
and emission. An emissive gain carries values above one. Normal maps use
tangent-space Y conversion and renormalization. Masks share base alpha.
Occlusion uses red, roughness green and metallic blue. A shared UV transform
survives on the output. Mixed integral scales on the same UV set can be sampled
into a shared repeat tile. Distinct UV sets, mixed fractional repeat scales
and custom mip or derivative inputs cannot be baked together.

Each input graph is bounded to 128 nodes and 48 levels. Each bake permits up to
eight 8-bit source images of at most 8192 pixels per edge and 128 MiB of source
data in total. Output is capped at 512 pixels per edge and 12 million pixel-node
evaluations. Generated PNGs share a 64 MiB limit per export. Resampling and
8-bit quantization can alter detail. Unrecognized functions, custom code and
dynamic effects require inspection. The exporter never executes code from
material graphs.

## Verify

Run `python3 tests/toolkit_unreal_materials.py -v` from the repository root.
These tests use synthetic editor objects and Pillow to check actual baked
pixels, parameter precedence, GLB references, failure states and reruns.

For a real readback, set `SCHWARTZ_MATERIAL_INPUT` to an existing export's
`scene.json` and `SCHWARTZ_MATERIAL_PROBE` to a new directory outside the
source project. Launch the same project in a Python-enabled Unreal editor
commandlet with `-run=pythonscript -script=/absolute/path/to/tests/toolkit_unreal_material_probe.py -nullrhi -unattended -nop4`.
Compare the resulting `probe.json` records, changes, errors and warnings.
The probe reconstructs direct references without writing all source images.
Use the normal full import to verify the final images and geometry.


## Reproduce the static blend comparison

Run the following command using an empty output directory.

```sh
python3 tests/toolkit_unreal_material_witness.py /tmp/schwartz-material-test
```

This CPU diagnostic generates an industrial panel mask in memory. The red
channel blends steel and paint. The green channel modulates that colour before
a constant is added. `before.png` reproduces the neutral factor measured with
the exporter at commit `57766ff`. The test confirms that the retained direct
path still rejects that Add expression. `after.png` is the actual generated
base-colour PNG from the current translator.

The test evaluates all 147,456 pixels independently using the blend formula
and fails if any 8-bit channel differs by more than one. `result.json`
contains the property record, hashes and measured error. This synthetic input
isolates the conversion step. It has no scene lighting or UE reference capture.

## Verify real editor instances

Use a fresh disposable Unreal project with the Python Editor Script Plugin
enabled. Set `UE_EDITOR` to the editor commandlet executable and `PROJECT` to
the temporary project file. Run these commands from the repository root.

```sh
export SCHWARTZ_MATERIAL_PROBE="$(mktemp -d)"
"$UE_EDITOR" "$PROJECT" -run=pythonscript \
  -script="$PWD/tests/toolkit_unreal_material_transient.py" -nullrhi -unattended -nop4
python3 tests/toolkit_unreal_material_validate.py "$SCHWARTZ_MATERIAL_PROBE" \
  --public "$SCHWARTZ_MATERIAL_PROBE/summary.json"
```

The commandlet generates a default mask and two alternate 16 × 16 PNGs.
It imports these with saving disabled and wires a transient material graph.
The two transient instances each override a scalar, a vector and a texture.
The commandlet repeats the conversion in fresh converter instances and checks
for saved assets. The CPU validator independently evaluates the blend from
the source alpha bytes, checks UV1 scale and offset, verifies the source links
and confirms that the two output digests differ. It writes `validation.json`.
The optional `--public` output contains no filesystem paths. These checks cover
source translation and bake arithmetic without a viewport or GPU rendering.
