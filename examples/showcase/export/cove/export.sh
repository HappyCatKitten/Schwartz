#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
: "${UE_EDITOR:?Set UE_EDITOR to the absolute UnrealEditor-Cmd path}"
test -x "$UE_EDITOR"
mkdir -p lab/elevation qa elevation/qa elevation/ue/Content/Smugglers_cove
python3 -c 'from PIL import Image'
python3 fetch.py
printf '%s  %s\n' 914ef1949b309734d872cdac2061a058dc049974be1027d11b9ddceca33156c6 ue/Content/Smugglers_cove/scenes/SC_demo_scene.umap | sha256sum --check
echo "Extracting terrain and saved landscape texture data"
for dir in scenes materials; do
  if ! test -d "elevation/ue/Content/Smugglers_cove/$dir"; then
    cp -al "ue/Content/Smugglers_cove/$dir" elevation/ue/Content/Smugglers_cove/
  fi
done
bash run.sh Terrain
bash elevation/run.sh Probe
python3 elevation/stitch.py
bash elevation/run.sh Weights
python3 elevation/weight_atlas.py
if ! test -f lab/terrain/merged_grass.r8; then
  bash elevation/run.sh Disambiguate
  python3 elevation/weight_atlas.py
fi
echo "Retrieving the nineteen placed rock and cliff scans"
python3 fetch_rocks.py
python3 inventory.py
bash run.sh Layout
python3 source_stats.py
echo "Exporting static geometry, then large rocks in serial batches"
COVE_FILTER='/(ships|foliage|props|structures)/' bash run.sh Meshes
for batch in 1 2 3 4; do
  echo "Terrain geometry batch $batch of 4"
  COVE_FILTER='/terrain/' COVE_LIMIT=5 bash run.sh Meshes
  cp qa/Meshes.log "qa/Rocks$batch.log"
done
bash run.sh Shrubs
python3 assemble.py
test -f lab/scene.json
python3 validate.py
python3 qa/verify_routes.py
