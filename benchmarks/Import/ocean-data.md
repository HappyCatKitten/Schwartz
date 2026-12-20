# OceanResearch data fidelity

The [independent editor readback](ocean_probe.py), CLI export, agent export and both editable projects produced the same normalized ocean record on `/Game/Maps/L_Dev_Ocean`. The two web packaging passes also produced identical scene metadata and binary world files. The [measured values and digests](ocean-data.json) cover the original fishing boat. The separate [public demo](../../examples/ocean_research/README.md) replaces the hull mesh with RV Sable.

## Reproduce

Use the trusted upstream checkout pinned in the [example](../../examples/ocean_research/README.md#reproduce-the-import), Python 3.11 or newer, the [toolkit dependencies](../../docs/agent-toolkit.md#install) including MCP, and a compatible Unreal editor. These results used Unreal 5.9.0. Set `UE_EDITOR` to the absolute path of UnrealEditor-Cmd. Run from the Schwartz checkout, using a fresh trial directory alongside the unpacked source project.

```bash
export SCHWARTZ_ROOT="$PWD"
work=/absolute/path/to/trusted/workspace
python3 benchmarks/Import/ocean_verify.py --trusted --regenerate \
  --source "$work/OceanResearch/OceanResearch.uproject" --run "$work/ocean-trial" \
  --out "$work/ocean-trial/ocean-data.json"
```

This invokes [repeat.py](repeat.py) for separate CLI and MCP exports and 256-pixel texture cooks. A third, headless editor process reads source values directly in a fresh content-only project. The probe stages the map and packages using the toolkit launcher, without importing the toolkit's ocean parser. If the physics body has not finished loading, the probe forces the hull mesh export and rejects any remaining zero mass or inertia. The first cold probe exposed this initialization hazard. A zero value is never substituted from a demo preset.

The ocean adapter supplies its own player. In content-only mode, loading the project’s default game mode also loads a performance widget that calls GetOceanPerformanceStats from the excluded C++ module. The adapter now explicitly skips this startup path and logs why. Other conversions keep the regular game-mode and vehicle resolver.

Keep packages, graph pins, geometry, textures and trial directories local. Share only aggregate measurements. To recheck the same inputs offline, omit `--regenerate`, `--trusted` and `--out`. The optional `--probe PATH` points to a separately captured snapshot. Use `python3 benchmarks/Import/test_ocean_data.py -v` for small synthetic tests without Unreal.

## What was measured

| Input | Check |
| --- | --- |
| Waves | Both enabled UE structures, including direction, amplitude, wavelength, speed and steepness. A measures 0.6 m high in amplitude and 30 m in wavelength. B measures 0.3 m and 15 m. |
| Hull | 29,707.23828125 kg, inertia tensor, centre of mass, linear damping 0.10000000149, angular damping 4, propeller, seven drive and six buoyancy settings. |
| Anchors | Six distinct buoyancy points and two wake anchors. World positions are projected onto the hull's local bow, up and starboard axes, converted to metres and rounded to nine decimal places. |
| Weather | Six execution paths, 48 scalar values and 12 interpolation endpoints. The verifier follows the outgoing switch branches by link, independently of generated node names and storage order. |
| Camera | The boat owns the saved camera. Its position, forward vector, up vector, aspect and horizontal FOV match the editor. The derived 6 m aim point and vertical FOV of 58.7155° are checked within 10⁻¹² m or degrees. Packed camera angles are rederived from the editable aim. |
| Web inputs | Both [packaging passes](../../tools/agent/packager.py) rebuilt the hull, water grid, and Landscape bindings plus the 56 × 50 non-flat seabed patch. [Geometry checks](ocean-geometry.md) cover the complete Landscape. |

The checker compares normalized JSON by sorted-key SHA-256, preserving array order and numeric types. It separately checks the original project inventory and paired conversion fingerprints. In this run 326 mutations were rejected, including lost values, non-finite fields, repeated graph assignments, a detached camera and plausible edits to each weather branch. Plausible edits remain valid design changes in the toolkit. They fail the comparison to this particular source.

## Where the engines differ

* The [Rust water sampler](../../docs/swell.md) and Schwartz shaders evaluate two wave trains. The original material graph, opaque fallback and shader effects are not executed. The player integrates phase and blends six parameter ranges in [ocean.js](../../tools/agent/ocean.js).
* The [Rust hull solver](../../docs/buoyancy.md) advances at 120 Hz, with thrust, damping and six point forces. Browser code uses a simplified seabed contact model. The same constants cannot establish matching Chaos response.
* The wake uses the midpoint and half-width of the stern anchors and four samples of past travel. Schwartz draws the foam and rain effects. Niagara systems and their exact particle counts are absent.
* The player remaps weather values to its own sky, light, fog and rain scales. Its blends, clouds, lightning, sound, controls and interface are independent implementations. The probe verifies literals and pin connections without evaluating Blueprint or C++ code.
* Source-camera mode follows the saved offset and aim with heading, lens and clearance adjustments. It does not simulate the Unreal Spring Arm. The director tour uses original Schwartz shots.
* The report retains named unsupported actors and the sky material substitution. This check ends at packaged inputs. Visual agreement, frame rate and simulated trajectories require separate measurements.
