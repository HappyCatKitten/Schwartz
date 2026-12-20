# Shot import and grey-card calibration

An Unreal export includes a versioned `shot` block in `scene.json`. The collector visits components on the loaded actors, including Blueprint lights, and records the originating project, map package, engine version and map SHA-256 when available. Scope follows the loaded level or region. Object paths identify source dependencies. The audit never grants redistribution rights.

The converter saves the same audit in `schwartz.json → unreal.shot` and `conversion/report.json → shot`. Each source component keeps its original values, enabled overrides, mapping, named exceptions and retained properties (`sourceOnly`). A local light’s `target` links to its editable actor. Edit the actor or `lighting` settings to change the build. The source audit stays local. Runtime packs contain only validated controls and light shapes.

[Lower Sector measurements](lower-shot.json) · [OceanResearch measurements](ocean-shot.json) · [Direct light and orientation checks](../../tests/toolkit_unreal_shot.py)

## Reproduce

From the repository root with the usual offline import dependencies installed, run

```sh
python3 -m unittest discover -s tests -p 'toolkit_unreal_shot.py'
python3 benchmarks/Parity/shot.py
python3 benchmarks/Parity/shot.py --scene /path/to/export/scene.json --out /tmp/shot-check.json
```

For a standalone editor probe, call `runpy.run_path(path_to_unreal_shot_export)["collect"](actors, source, unreal)`. The source dictionary contains `project`, `map` and `engine`. Previous exports without a shot block keep their legacy conversion.

The CPU check round-trips the binary SCWORLD records. It verifies source accounting, active override coverage, position, orientation including roll, shape, cone, panel dimensions, intensity, colour, range and shadow flags. A separate 18% neutral receiver sits 2 m below an unshadowed 40 × 20 cm panel with a 10 m range and +1 EV exposure. The fixture derives its lumen input from the static bake’s softened inverse-square law and quartic window. The actual bake evaluator must return 0.18 ± 0.000001 in each exposed linear RGB channel. This isolates direct diffuse calibration. GPU panel integration, tone mapping, adaptation and final image quality require separate measurements.

## Mapping limits

- Unreal centimetres become metres with XYZ reordered to XZY. Local +Y, +Z and +X become width, height and emission along Schwartz +X, +Y and −Z. Byte colours use sRGB decoding. The light actor stores square roots because the renderer squares the channels.
- The adapter converts candelas, lumens, nits and legacy inverse-square units. It names EV-only, profile-driven and polynomial falloff exceptions. A shared gain fits bright sources to runtime limits. The compensating exposure also affects unscaled emissive textures. More than 32 local lights triggers a reported selection by peak candela then path.
- Rectangles use the panel module and its limited shadow atlas. Point and spot shadow visibility is baked. Directional shadows use a global module that rectangular emitters also require. The spot’s inner falloff and static panel centre sample differ from Unreal.
- Sky intensity and linear tint drive the existing environment. Captured cubemaps, reflection probes and atmosphere materials remain source properties. Fog maps the first layer’s horizontal extinction at height zero and its exponential height scale. The near-field fade, multiple scattering and other layers differ.
- Full-weight unbound volumes resolve by priority and source path. A selected camera wins last. Fixed bias, bloom, vignette and neutral global contrast and saturation map to scalar controls. Bounded and partially blended volumes, adaptation, LUTs and unsupported overrides remain explicit exceptions. OceanResearch keeps its animated weather controller.

On the MA_Mod03 export the check covered 25 components, including all 15 local lamps. Four of 28 active overrides mapped to runtime controls. The other 24 have individual explanations. Two camera records had no active overrides. Three reflection captures and the sky atmosphere retained source data only.
