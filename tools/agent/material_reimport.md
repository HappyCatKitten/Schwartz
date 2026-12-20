# Refresh an imported level without losing surface edits

Use a fresh output directory for each conversion. The previous project stays readable and untouched. An exported scene bundle needs no Unreal installation.

```sh
./schwartz unreal convert first/scene.json --out Harbor-v1 --no-build
./schwartz --project Harbor-v1 move Door --roughness 0.22 --color 0.42,0.65,0.9
./schwartz unreal convert updated/scene.json --preserve-materials Harbor-v1 --out Harbor-v2
```

Replace `Door` with a name from `./schwartz --project Harbor-v1 list`. The same option works with a trusted `.uproject`. For `--all-maps`, point it at the prior collection root. Maps match by Unreal package path, independent of their order. A newly added map starts with its exported values.

MCP exposes the same option through `schwartz_unreal_convert`. Use a workspace-relative `preserve_materials` path and a new `out` path.

## What carries forward

- Actor colour, roughness, metallic, glow and registered material bindings follow the original actor, component, instance index and source mesh. Renaming a display label is safe. A reordered instanced-mesh array can change what an Unreal instance index means. Check those placements after export.
- Registered material manifests, derived normal and ORM maps and referenced texture planes transfer. Unreferenced files stay in the previous directory.
- Cooked slot edits to colour channels, normal strength, roughness, metallic, emission, flags, cutoff, UV scales, transmission and packed texture planes are compared against the last clean import. Matching uses the source mesh, named slot and material path. A changed local field wins if the incoming source also changed that field. The report names each conflict. The fresh source supplies untouched fields.
- Projector tints, emission, roughness, edge fade and custom projected images follow the source projector and material. A changed image can use a separate atlas slot so it leaves other projectors alone. Incompatible dimensions and exhausted atlas capacity are reported.
- Level geometry, transforms, lights, cameras and gameplay use the new import. New local actors and unrelated project files stay in the previous directory. Missing or ambiguous source matches appear as skipped edits. Conversions made before this feature can recover actor edits from the prior conversion report. They have no clean baseline for detecting edited slots or projector values.

## Reading the result

Open `Harbor-v2/conversion/index.html`. **Materials** lists source paths, graph properties, approximation reasons and translated swatches under fixed lighting. Search for a source, node, texture or property and filter by status. A factor swatch uses available source factors or neutral grey if the cooked surface was unavailable. “Unverified” means the source export lacks a per-property graph record. A swatch is a diagnostic preview. It does not measure rendered scene parity.

**Reimport** lists transferred, conflicting and skipped edits. Inspect `conversion/report.json` for `materialReimport`, `materialReview.sources`, `materialReview.decalSources` and the slot or projector bindings. The editable project keeps its untouched source baseline in `schwartz.json → unreal.materialImport`. Source parameter records are provenance. Apply local changes to the actor or cooked material and change the upstream graph in its authoring project.

Run `python3 -m unittest discover -s tests -p 'toolkit_unreal_reimport.py'` with the toolkit dependencies. Installing MCP also enables the stdio round-trip test.
