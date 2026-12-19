"""Look up only Poly Haven assets referenced by the exported Namaqualand scene."""
from pathlib import Path
import json
import re

ROOT = Path(__file__).resolve().parent
SCENE = ROOT / "source_materials.json"
AGENT = 'Schwartz-Namaqualand-Cooker/1.0 (CC0 landscape texture preparation)'

TERRAIN = ['gravelly_sand', 'sandy_gravel_02', 'rock_face', 'tiger_rock']


def layers():
    mats = {key.split('/')[-1]: val for key,val in json.loads(SCENE.read_text())['materials'].items()}
    targets = [(name,'MI_Landscape_01a_Showcase') for name in TERRAIN]
    rock, foliage = [], []
    for m in sorted(mats):
        if not m.startswith('MI_'):
            continue
        refs = mats[m]['texture_paths']
        names = [re.search(r'/T_(.*)_diff_4k$', s).group(1) for s in refs if s.endswith('_diff_4k')]
        if len(names) != 1:
            continue
        is_foliage = any(r.endswith('_art_4k') for r in refs)
        (foliage if is_foliage else rock).append((names[0],m))
    return targets + rock + foliage
