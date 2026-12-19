#!/bin/bash
set -euo pipefail
: "${UE_EDITOR:?Set UE_EDITOR to the absolute UnrealEditor-Cmd path}"
test -x "$UE_EDITOR" || { echo "UE_EDITOR must name an executable" >&2; exit 1; }
source_zip="${1:-LowerSector.zip}"
case "$source_zip" in
  /*) ;;
  *) source_zip="$PWD/$source_zip" ;;
esac
cd "$(dirname "$0")"
python3 stage.py "$source_zip"
echo 'Reading MA_Mod03 and exporting scene geometry and decals'
bash run.sh Scene
echo 'Reading cameras and post-processing settings'
bash run.sh Cameras
python3 validate.py lab
