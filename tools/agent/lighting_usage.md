# Bake lighting for a Schwartz project

Place some stationary geometry, frame the scene, then run these commands from the project directory.

```sh
schwartz lighting bake --resolution 128 --samples 16 --json
schwartz inspect --angles 4
schwartz build --web
```

The CPU baker needs NumPy, SciPy, Pillow and two optional Python wheels. Install the wheels in the environment that runs the toolkit with `python -m pip install xatlas==0.0.11 embreex==4.4.0.post1`. No browser or GPU is required for a diffuse bake.

The baker unwraps each mesh into a second UV set, preserves the material UVs and allocates a separate lightmap tile for each static mesh instance. Embree traces sky visibility, soft sun shadows, ambient occlusion, direct point lighting and one diffuse bounce. The resulting transfer maps respond to the engine's sky and sun intensity. Changing the sun angle requires a fresh bake.

- `--resolution` sets the tile width in texels, from 16 to 1024. Double it for finer shadow detail at roughly four times the texel count.
- `--samples` sets the hemisphere samples per texel, from 1 to 1024. Raise it to reduce noise in indirect light. Start at 16 for iteration.
- The JSON result reports receivers, covered texels, atlas layers, lights and warnings. Inspect the baked scene from several angles to check contact shadows.

## Add glossy reflections

```sh
schwartz lighting bake --resolution 128 --samples 16 --reflections \
    --position 1,2,3 --edge 128 --reflection-samples 64 --json
schwartz build --web
```

This command also compiles a temporary WebAssembly build and renders six HDR views through the real engine. It needs the web build toolchain, Node, Playwright and a Chromium browser with WebGL 2 floating-point render targets. Set `CHROME_BIN` to select Chromium or `SCHWARTZ_GPU=software` to try SwiftShader.

Place the probe in open space near the reflective object. Without `--position`, it uses the scene camera's eye. `--edge` selects 128, 192 or 256 pixels per face. `--reflection-samples` selects 16–4096 samples for GGX filtering. The [reflection atlas](../../docs/reflections.md) stores six roughness levels and radial depth. A zero `reflection.nearbyPixels` count means the probe saw only distant light. Move it within 64 metres of the subject.

## Files and limits

A successful bake replaces `.schwartz/bake/` with the cooked `stage.scw`, scene and surface manifests, packed textures, `lighting-*.png`, a `bake.json` fingerprint and optional `reflection.scre`. Source assets remain unchanged. Inspection and web builds consume the cache automatically. A changed scene or referenced asset causes the build to fall back to dynamic lighting and report a warning. Bake again to refresh it.

Only stationary, visible, non-glass geometry contributes to diffuse baking. Dynamic bodies and actors with gameplay actions stay unbaked. If a lamp moves, local diffuse light stays dynamic. Bounce uses average material colour and emission, and masked geometry casts solid shadows. One static box-projected probe works best within a single room. It can show objects in their capture pose after they move.

See the [numerical and capture tests](../../tests/toolkit_lighting.py) and the [reflection baker](../../examples/showcase/bake/reflections/README.md).
