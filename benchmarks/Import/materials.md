# Material transfer checks

[Source and packed channels](material-inputs.json) · [Contact sheet checksums](material-views.json) · [Independent Lower Sector cook](../../examples/showcase/materials/lower/README.md) · [OceanResearch conversion](../../examples/ocean_research/README.md)

These checks cover the editable imports of Lower Sector MA_Mod03 and OceanResearch L_Dev_Ocean. The CPU sheets show material assignment and surface colour before lighting. They do not measure shading quality or frame rate.

| Lower Sector input | Earlier agent conversion | Audited import |
| --- | ---: | ---: |
| Projectors assigned to geometry | 0 | 51 |
| Placements with the authored paint mask | 0 | 73 |
| Panes with constant opacity and Fresnel index | 0 | 6 |
| Fixtures with 1 Hz emission | 0 | 3 |
| Charging hoses with authored colour | 0 | 2 |

The older export discarded every DecalActor. The importer now allocates 12 projected image layers for 15 material identities. It keeps sort order, placement, tint, emission, opacity and roughness. The 51 projection matrices match the independent source-specific export exactly. Normalised material parameters differ by less than 0.000001 after accounting for the dedicated profile's emission gain. Every projector overlaps at least one recipient's bounds. A projector may still lie outside both camera views.

The generic texture product now handles the RGB panel mask on M_Tower8x and the blue-channel mask on M_Wall6x. It converts the source sRGB mask to linear coverage before filtering. The six glass panes carry 0.6 opacity and a 1.52 refractive index. The former neutral grey on ChargeHose_01 and ChargeHose_2 came from an unconnected BaseColor input on M_Hose_temp. The commandlet reads the live input through UE's temporary editor-data export. UE 5.9 reports linear RGB (0.584314, 0.098039, 0.039216). Both generic assignments match.

## Source correspondence

The [audit](material-inputs.json) includes a representative actor ID, label and imported mesh for every material. Each entry identifies source asset paths, colour space, channel selection and active UV set. The checks read the GLB and the generated NPZ and WebP files independently, including repeated placements and section overrides. The material swatch is stable across both views and the palette.

* Lower Sector uses 1,348 mesh placements with 36 surface identities. The 25 unique DirectX normal maps have green inverted once during export. The 31 textured normal inputs include material instances that reuse those maps.
* OceanResearch uses two normal maps on the source boat. Both already have Unreal's green inversion flag. Export leaves their source bytes untouched. The audit compares XY against the actual exported PNG after per-channel resampling. A second inversion fails the check. This verifies texture transfer separately from tangent-frame and lighting tests.
* All mapped surfaces in these captures sample UV0. The game stores the active UV pair and the second pair in the vertex. The editable mesh keeps the unused UV2 and UV3 pairs on Workshop_Tool2 and all three source boat sections. Simultaneous per-map UV transforms still use the first mapping and generate a conversion warning.
* The white Screen on the fishing boat is a source metallic factor. The neutral M_Ocean_Master grid and Untextured Landscape are intermediate surfaces. The ocean adapter hides that grid and draws displaced water. It replaces the landscape placeholder with sand and rock. The source water graph's linear interpolations, BlendAngleCorrectedNormals function and computed opacity are named exceptions. Its layer painting and visibility masks are also outside this conversion.
* The public Sable sheet uses the original Schwartz survey boat. The source-boat audit uses the private conversion. No third-party boat textures, source project packages or Unreal binaries are required to run the fixture tests.

## Reproduction

Use Python 3.11 or newer, NumPy, Pillow with WebP, SciPy, DejaVu Sans fonts and a C99 compiler called `cc`. Run from the repository root. The fixture tests read only checked-in code and aggregate reports.

```sh
python3 -m unittest discover -s tests -p toolkit_materials.py
python3 -m unittest discover -s benchmarks/Import -p test_material_audit.py
```

For the full check, use private, trusted workspaces. Supply an Unreal commandlet export and its converted Schwartz project for each source. Retain all GLBs, PNGs, generated NPZ files and `conversion/report.json`. Both generic imports here used size 256. The independent Lower Sector workspace needs `lab/scene.json`, `cooked/actors.json`, `cooked/meta.json` and `cooked/pack.json`. Use the original unmodified MA_Mod03 source in both conversions. Generate the earlier Lower Sector comparison with the pre-material toolkit, for example revision `f66fd77`, keeping the project outside the repository. Repeat in the current revision, then compare both directories. The project is trusted input to the editor.

```sh
schwartz unreal export "$LOWER_UPROJECT" --out lower-export
schwartz unreal convert lower-export/scene.json --out lower --size 256
schwartz unreal export "$OCEAN_UPROJECT" --ocean-research --out ocean-export
schwartz unreal convert ocean-export/scene.json --out ocean --size 256

P=benchmarks/Import
python3 "$P/material_audit.py" --lower-export lower-export --lower lower \
    --before "$OLD_LOWER" --reference "$LOWER_WORKSPACE" \
    --ocean-export ocean-export --ocean ocean --sable "$SABLE" > material-inputs.json
python3 "$P/material_views.py" --before "$OLD_LOWER" --after lower \
    --sable "$SABLE" --out media > material-views.json
```

Omit `--sable` if no public replacement project is available. The [Sable recipe](../../examples/ocean_research/README.md) rebuilds the optional public example. Avoid pointing it to a private boat conversion.

The CPU helper clips geometry to a 3 cm near plane, computes perspective-correct UVs and uses a depth buffer. The upper views show Street, the lower views Bridge. ID colours use the material name. Projector IDs replace the receiving ID where opacity exceeds 1/255. The unlit frames use bilinear colour, linear masks and planar decal projection. Glass is a diagnostic alpha composite. Lighting, emission, mip filtering, refraction, dynamics and post-processing are excluded. The six-column palette includes all 36 surface identities followed by the 15 projected materials, including those outside the camera frusta.

The audit checks 77,856,768 packed channel values for Lower Sector, 3,145,728 projected image values and 1,572,864 packed values for OceanResearch. Counts include repeated material bindings. These counts measure byte transfer only. The reproduction checks fail on an unexplained neutral material, a missing or reassigned surface, a lost spare UV, inconsistent source green orientation, a mismatched packed channel or a missing candidate projector.
