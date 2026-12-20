#!/usr/bin/env bash
# Build the original district and a bank of separately ranged virtual models.
set -euo pipefail
out="$1"
if [[ "$out" != /* ]]; then out="$PWD/$out"; fi
cd "$(dirname "$0")/../.."
cargo run --locked --release --no-default-features --features partition,levels,clusters \
  --example meridian -- --scale "$out"
python3 build.py --compact --modules \
  stream_budget,partition,levels,water,shadows,indirect,reflections,taa,bloom,volumetrics,skies,finishes,geometry_traversal,geometry_residency,visibility_buffer,profiling \
  --sdk-only --sdk "$out/scale-sdk.mjs"
