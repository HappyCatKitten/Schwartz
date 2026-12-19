from pathlib import Path
import json,re
root=Path('ue/Content')
p=root/'Smugglers_cove'
assets={}
def refs(f):
 if not f.exists():return []
 return sorted(set(x.decode() for x in re.findall(rb'/Game/Smugglers_cove/(?:materials|textures|meshes)/[A-Za-z0-9_/]+',f.read_bytes())))
names=refs(p/'scenes/SC_demo_scene.umap')
meshes=[n for n in names if '/meshes/' in n]
mats={n for n in names if '/materials/' in n}
for n in meshes:
 v=[m for m in refs(root/(n[6:]+'.uasset')) if '/materials/' in m]
 mats.update(v);assets[n]=v
todo=list(mats)
while todo:
 n=todo.pop()
 v=refs(root/(n[6:]+'.uasset'))
 assets[n]=[m for m in v if m!=n]
 for m in v:
  if '/materials/' in m and m not in mats:todo.append(m);mats.add(m)
assets['@scene_materials']=[n for n in names if '/materials/' in n]
assets['@scene_meshes']=meshes
(Path('lab')/'source_inventory.json').write_text(json.dumps(assets,indent=2))
print('mesh',len(meshes),'materials',len(mats),'textures',len({x for v in assets.values() for x in v if '/textures/' in x}))
print(assets['@scene_materials'][:10])
