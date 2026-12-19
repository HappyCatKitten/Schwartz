#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
: "${UE_EDITOR:?Set UE_EDITOR to the absolute UnrealEditor-Cmd path}"
test -x "$UE_EDITOR"
mkdir -p lab/hero qa hero/ue/Content hero/qa
python3 fetch.py
printf '%s  %s\n' 1f7b9f58ac4508bce0d8182b4d1cb5da5931e519a2930fb06d58214005075f2a ue/Content/Namaqualand/Levels/Showcase.umap | sha256sum --check
bash run.sh Terrain
bash run.sh Scene
python3 validate.py
bash run.sh Lods
cp ue/Namaqualand.uproject hero/ue/
cp -r --parents ue/Content/Namaqualand/Materials ue/Content/Namaqualand/Meshes/{Foliage/NN/*quiver*,General/NN/*cliff*,General/NN/*dead*,Foliage/LP/*quiver*,General/LP/*cliff*,General/LP/*dead*} hero/
bash hero/run.sh FromSource
python3 index_hero.py
python3 validate_hero.py
python3 validate_lod.py
