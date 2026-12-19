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
exec "$python" "$here/terrain_bake.py" "${options[@]}"
