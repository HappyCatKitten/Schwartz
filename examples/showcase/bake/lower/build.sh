#!/usr/bin/env bash
# Build the offline CPU helper(s) and run asset-free tests.
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
compiler=${CXX:-c++}
python=${PYTHON:-python3}
export PYTHONDONTWRITEBYTECODE=1
export OPENBLAS_NUM_THREADS=1
"$python" - <<'PY'
import sys
import numpy
import PIL
from PIL import features
if sys.byteorder != "little":
    raise SystemExit("The binary exchange format requires a little-endian host")
if not features.check("webp"):
    raise SystemExit("Use a Pillow build with WebP support")
print("NumPy", numpy.__version__, "Pillow", PIL.__version__)
PY
opts=(-O3 -std=c++17 -fopenmp -Wall -Wextra -Wpedantic)
if [[ ${BAKE_NATIVE:-0} == 1 ]]; then
    opts+=(-march=native)
fi
inc=${EMBREE_INCLUDE_DIR:-}
lib=${EMBREE_LIBRARY_DIR:-}
if [[ -n ${EMBREE_ROOT:-} ]]; then
    inc=${inc:-$EMBREE_ROOT/include}
    if [[ -d "$EMBREE_ROOT/lib" ]]; then
        lib=${lib:-$EMBREE_ROOT/lib}
    else
        lib=${lib:-$EMBREE_ROOT/lib64}
    fi
fi
if [[ -n "$inc" ]]; then
    opts+=("-I$inc")
fi
if [[ -n "$lib" ]]; then
    lib=$(cd -- "$lib" && pwd -P)
    opts+=("-L$lib" "-Wl,-rpath,$lib")
fi
for target in trace-light trace-local; do
    "$compiler" "${opts[@]}" "$here/$target.cpp" -lembree4 -o "$here/$target"
done
"$python" "$here/test_lightmap.py" -v
