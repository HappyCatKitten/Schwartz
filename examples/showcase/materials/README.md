# Schwartz material cookers

Rebuild the browser materials and HDR lighting for three CC0 scenes. The Python scripts work without an Unreal installation or a GPU. Geometry and scene placement are separate inputs to the renderer.

| Scene | Input | Full and compact output |
|---|---|---|
| [Lower Sector](lower/README.md) | Michael Altuna’s original ZIP and included decal maps | 25 surfaces and 12 projected decals |
| [Namaqualand](nama/README.md) | Poly Haven PNGs and included masks | 36 surfaces, fog, variation noise and a 4K sunrise |
| [Smuggler’s Cove](cove/README.md) | Poly Haven PNGs and included project-specific maps | 47 surfaces, ocean settings and a 4K cloud sky |

## Build from a fresh machine

Use Python 3.12 with pip and curl on your PATH. From this directory, create and activate a virtual environment and install the pinned packages.

    python -m venv .venv
    source .venv/bin/activate
    python -m pip install -r requirements.txt

In PowerShell the activation command is .venv\Scripts\Activate.ps1. For Lower Sector, download LowerSector.zip from [Michael Altuna’s project page](https://michaelaltuna.com/lowersector). Keep the original ZIP intact. Its expected SHA-256 is 09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb.

    python build.py all --lower-source /path/to/LowerSector.zip

To build one scene, use its command below.

    python build.py lower --lower-source /path/to/LowerSector.zip
    python build.py nama
    python build.py cove

The Poly Haven cookers fetch only the recorded maps from the public download service. Downloads are throttled and checked against pinned lengths and digests. Allow roughly 2 GiB including the external ZIP, Python environment, cache and generated output. The Namaqualand download cache lives in nama/raw and can be removed after a successful build. Cove reuses previously verified layers on subsequent runs. Use an empty output directory after changing an input or recipe.

## Outputs and verification

The default destination is `cooked/<scene>` for the full arrays and `cooked/<scene>/compact` for the smaller arrays. Pass --out to change the parent directory. Each profile has its own index.json and WebP files. Both profiles share the HDR file, sky.json and lighting.json where present. Read the scene instructions above for per-channel semantics and sky orientation.

Compare an existing build against the reference SHA-256 hashes without any network requests.

    python build.py all --check

You can also check an individual scene with `python build.py cove --check`. The reference covers all 676 WebPs, the six material indexes and the two default HDRs. Image encoders can vary across platforms. The optional byte check reports those differences. The lighting integrator separately tests spherical-harmonic normalization and the integrated HDR mean on each sky build.

## Provenance

Michael Altuna released Lower Sector under [CC0](lower/LICENSE-ASSETS.txt). [Poly Haven’s assets](https://polyhaven.com/license) are CC0. The override PNGs preserve selected channels or reduced source textures from those projects, including maps with project-specific UV layouts. Only those inputs and the numeric material parameters are included from the source projects. The kit excludes Unreal Engine code and built-in assets.
