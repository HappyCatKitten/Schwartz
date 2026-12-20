#!/usr/bin/env bash
# Create a matched legacy archive and four-plane archive with identical cameras.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="${1:?Pass an output directory}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
cargo run --release --example material_tiles --features levels,material_tiles -- "$out"
for phase in before after; do
    python3 build.py --compact --small --sdk-only --sdk "$out/$phase.mjs" \
      --level "$out/$phase.scw" --modules webgpu,shadows,bloom,reflections \
      --texture "$out/$phase.sctex" --stream
done
