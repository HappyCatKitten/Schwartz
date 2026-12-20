#!/usr/bin/env bash
# Same scene and renderer on both sides, only the local shadow module differs.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="${1:?Pass an output directory}"
mkdir -p "$out"
python3 build.py --compact --small --sdk-only --sdk "$out/before.mjs" --modules webgpu,tiled_lights,rect_lights,bloom
python3 build.py --compact --small --sdk-only --sdk "$out/after.mjs" --modules webgpu,tiled_lights,local_shadows,bloom
