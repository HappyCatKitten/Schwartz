#!/usr/bin/env bash
# Build, test and bake from an exported level and cooked materials.
set -euo pipefail
if (( $# < 3 || $# > 4 )); then
    printf 'Usage: %s <export-directory> <material-directory> <output-directory> [threads]\n' "$0" >&2
    exit 2
fi
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
python=${PYTHON:-python3}
export PYTHONDONTWRITEBYTECODE=1
export OPENBLAS_NUM_THREADS=1
bash "$here/build.sh"
options=(--source "$1" --materials "$2" --output "$3" --threads "${4:-5}")
"$python" "$here/lightmap.py" "${options[@]}"
exec "$python" "$here/local.py" "${options[@]}" --atlas "$3" --lights "$here/lights.json" \
    --samples 256 --area-samples 128 --patch-samples 16
