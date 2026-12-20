# Ocean Research

[Run the crossing](https://happycatkitten.github.io/Schwartz/#run/ocean-research) · [Start in heavy weather](https://happycatkitten.github.io/Schwartz/#run/ocean-research/heavy-storm) · [Watch the 60 fps film](https://happycatkitten.github.io/Schwartz/#watch/ocean-research) · [Compare effects](https://happycatkitten.github.io/Schwartz/#upgrades/20) · [Standalone player](https://happycatkitten.github.io/Schwartz/extras/ocean-research.html)

[![RV Sable in heavy weather in the Schwartz WebGPU player](../../docs/media/ocean-research.webp)](https://happycatkitten.github.io/Schwartz/#run/ocean-research)

Start with the seven-camera tour, then press **W** to take the helm. Steer with **A** and **D**, reverse with **S** and press **Escape** to leave the helm. On touch screens, tap **Drive** to show the helm. Drag to orbit and use the mouse wheel to zoom.

| Control | Effect |
| --- | --- |
| 5, 6, 7, 8, 9, 0 | Clear, cloudy, fog, rain, storm, heavy storm |
| C | Cycle through director, chase, survey, original camera and orbit |
| I | Inspect a point on the water, boat motion and frame rate |
| M, Space, H, F | Sound, pause, controls, fullscreen |
| R | Restart the crossing |
| ? | Set quality, automatic weather or lightning flashes |

Sound starts muted. With reduced motion enabled, the player starts in orbit with automatic weather and lightning disabled.

## What was imported

The [upstream project](https://github.com/N3onNarwhal/OceanResearch/tree/f2e160d46368a577e07492c9dc72c70944b00018) contains several maps. The ocean experiment lives in `/Game/Maps/L_Dev_Ocean`. A regular static export leaves the water grid opaque and loses the boat simulation. The OceanResearch adapter reads the two wave structures, six weather branches, six interpolation ranges, rain rate, hull mass and inertia, propeller position, six buoyancy points and two wake emitters directly from this map and its assets. The conversion retains a 1,009 × 1,009 Landscape with a flat outer seabed. The ground sampler and the visible island use the same heightfield and triangle diagonals.

Schwartz implements the [wave surface](../../docs/swell.md), [rigid hull](../../docs/buoyancy.md), sky, rain, lightning, sound, controls and cameras. Atmospheric values are mapped into the renderer’s lighting units. The island uses a generated sand and rock material. The lightweight grounding model checks hull points against the seabed and limits travel to the exported area. Foam follows recorded stern positions. The web player runs these systems in Rust, WebAssembly and browser shaders. It does not execute Unreal C++, Blueprints, UMG or Niagara. The conversion report lists the skipped actors.

The local conversion uses the imported fishing boat. The public player swaps **only the hull asset** for RV Sable, an original 15 m survey vessel with 78,102 triangles, 18 materials, transparent bridge windows and deck lights. The boat actor, propulsion and buoyancy settings are unchanged. The generator in this directory builds the mesh and surface maps without external model files.

## Reproduce the import

Install the [Agent Toolkit](../../docs/agent-toolkit.md#install) and set `UE_EDITOR` to a compatible UnrealEditor-Cmd. The source project targets 5.6. This conversion was checked in 5.9. Only run the editor on a trusted checkout. The adapter stages a temporary content project, omitting project binaries, configuration and custom plugins. The editor still reads the source packages.

Run from a fresh workspace with `schwartz` on PATH and `SCHWARTZ_HOME` pointing at this engine checkout.

```sh
git clone https://github.com/N3onNarwhal/OceanResearch.git
git -C OceanResearch checkout --detach f2e160d46368a577e07492c9dc72c70944b00018
schwartz unreal scan OceanResearch/OceanResearch.uproject --json
schwartz unreal export OceanResearch/OceanResearch.uproject --ocean-research --out export
schwartz unreal convert export/scene.json --out original --size 1536 --preview
```

Open `original/conversion/index.html` for the report and `original/dist/index.html` for the self-contained original. For a single pass, use `schwartz unreal convert OceanResearch/OceanResearch.uproject --ocean-research --out direct --size 1536 --preview`. The editor is only needed during extraction.

## Rebuild Sable with the agent

The equivalent MCP calls below assume a [trusted toolkit workspace](../../docs/agent-toolkit.md#connect-an-agent). The editor export requires `SCHWARTZ_MCP_UE=1`. Generate `SABLE.glb` in the workspace with Python, NumPy, SciPy and Pillow 10.1 or later.

```sh
python3 "$SCHWARTZ_HOME/examples/ocean_research/vessel.py" SABLE.glb
```

| Tool | Arguments |
| --- | --- |
| `schwartz_unreal_export` | `{"source":"OceanResearch/OceanResearch.uproject","out":"export","ocean_research":true}` |
| `schwartz_unreal_convert` | `{"source":"export/scene.json","out":"sable","size":256,"build":false}` |
| `schwartz_import` | `{"project":"sable","source":"../SABLE.glb","name":"Sable","size":1536}` |
| `schwartz_move` | `{"project":"sable","name":"BP_Boat","asset":"Sable"}` |
| `schwartz_doctor` | `{"project":"sable"}` |
| `schwartz_build` | `{"project":"sable"}` |
| `schwartz_playtest` | `{"project":"sable","width":640,"height":360,"out":"checks/helm"}` |

Reuse an existing `export/scene.json` by starting at the second row. The playtest advances 150 frames at 60 Hz with `forward` and `right` as throttle and steering inputs. It checks speed, grounding and movement. Agent recordings and benchmarks also advance the hull. The shipping player packs only placed assets. Keep the editable project and the original source archive separate from a public deployment.

## Record and test

Set `CHROME_BIN` and use Playwright as described in the [showcase test guide](../../tests/showcase/README.md). The capture script produces the two menu images and three before/after pairs. Each pair checks that the camera, wave clock and boat position remain identical. Move the `20-*.png` files to `Upgrades` in the [gallery capture tree](../showcase/REBUILD.md). Recording needs FFmpeg with libx264.

```sh
node "$SCHWARTZ_HOME/tests/showcase/ocean_research.mjs" --player sable/dist/index.html
node "$SCHWARTZ_HOME/tests/showcase/ocean_research.mjs" --player original/dist/index.html --original
node "$SCHWARTZ_HOME/examples/ocean_research/capture.mjs" sable/dist/index.html "Ocean Research" 2560
cp sable/dist/index.html "Ocean Research/Ocean Research.html"
SCHWARTZ_WEBGPU=1 node "$SCHWARTZ_HOME/examples/showcase/record.mjs" sable/dist/index.html "Ocean Research/Ocean Research.mp4" 1920 60
```

## Credits

OceanResearch by Avery Lanier, used under the [MIT license](../../tools/agent/ocean-LICENSE.txt). The player includes the notice. The original source includes third-party art. The public showcase uses Sable in place of the fishing boat and excludes the source character packs.
