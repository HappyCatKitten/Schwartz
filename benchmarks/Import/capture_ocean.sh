#!/usr/bin/env bash
# Capture editor data without invoking the production geometry exporters.
set -euo pipefail
: "${UE_EDITOR:?Set UE_EDITOR to the absolute path of UnrealEditor-Cmd}"
if [ "$#" != 2 ]; then
    echo "Usage: bash capture_ocean.sh /path/to/OceanResearch.uproject /path/to/new/readback" >&2
    exit 2
fi
here="$(cd "$(dirname "$0")" && pwd -P)"
root="${SCHWARTZ_ROOT:-$(cd "$here/../.." && pwd -P)}"
ulimit -c 0
python3 -IB - "$root" "$here" "$1" "$2" <<'PY'
import hashlib
import json
import os
from pathlib import Path
import sys
from unittest.mock import patch

root, here, source, out = map(lambda value: Path(value).resolve(), sys.argv[1:])
sys.path.insert(0, str(root))
from tools.agent import unreal_project as project

if not Path(os.environ["UE_EDITOR"]).is_absolute():
    raise ValueError("Set an absolute UE_EDITOR")
if out.exists() or out.is_relative_to(root) or out.is_relative_to(source.parent):
    raise ValueError("Use a fresh destination outside the project and repository")
for key in ("SCHWARTZ_FRACTURE_PLUGIN", "SCHWARTZ_CLOTH_PLUGIN"):
    os.environ.pop(key, None)
expected = {
    "Maps/L_Dev_Ocean.umap": "76da4ef4ac11fa59d76637f39cf91264dec0c5e65fb349f3070503bc8acc44fd",
    "Meshes/boat_fishing/StaticMeshes/SM_Boat.uasset": "c5cbbe550101d705686e64d548f11beaf798c88e6cd87c375495e5a387323d68",
}
def hashes():
    return {f: hashlib.sha256((source.parent/"Content"/f).read_bytes()).hexdigest() for f in expected}
if hashes() != expected:
    raise ValueError("Expected the pinned OceanResearch packages")
with patch.object(project, "SCRIPT", here/"capture_ocean.py"):
    project.export_project(source, "/Game/Maps/L_Dev_Ocean", out, content_only=True)
if hashes() != expected:
    raise RuntimeError("Input package digest changed during capture")
for name in ["native.glb", "sections.json", "landscape.r16", "scene.json"]:
    if not (out/name).is_file() or not (out/name).stat().st_size:
        raise RuntimeError(f"No {name} produced")
(out/"source.json").write_text(json.dumps(expected, indent=2)+"\n")
print(out)
PY
