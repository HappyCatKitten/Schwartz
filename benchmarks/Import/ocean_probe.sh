#!/bin/sh
set -eu
: "${UE_EDITOR:?Set UE_EDITOR to the absolute path of a trusted UnrealEditor-Cmd}"
: "${SCHWARTZ_ROOT:?Set SCHWARTZ_ROOT to the Schwartz checkout}"
exec "${PYTHON:-python3}" -B "$(dirname "$0")/ocean_probe.py" "$@"
