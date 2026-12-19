#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p lab/near qa
if [ "$#" -gt 0 ]; then
  names=("$@")
else
  mapfile -t names < <(python3 -c 'import json; print(*json.load(open("near-targets.json")),sep="\n")')
fi
for name in "${names[@]}"; do
  test -n "$name" && [[ "$name" =~ ^SM_[a-z0-9_]+$ ]] || exit 1
  if ! test -s "lab/near/$name.glb"; then
    python3 -c 'import shutil; assert shutil.disk_usage(".").free>2.45*1024**3, "Insufficient disk space for an additional commandlet"'
    echo "Building $name from the original mesh"
    src="ue/Content/Smugglers_cove/meshes/terrain/$name.uasset"
    before=$(sha256sum "$src")
    COVE_NEAR_MESH="$name" bash run.sh Near
    test "$before" = "$(sha256sum "$src")"
    cp qa/Near.log "qa/Near-$name.log"
  fi
  python3 near.py "$name"
done
