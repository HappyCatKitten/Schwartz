import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w/'lab'
def read(o,n):
 try:return o.get_editor_property(n)
 except:return getattr(o,n,None)
def xyz(v):return [v.x,v.y,v.z]
def asset(o):return o.get_path_name().rsplit('.',1)[0] if o else None
def run():
 s=json.loads((out/'scene.json').read_text())
 root=w/'ue'/'Content'
 lookup={p.as_posix().lower():'/Game/'+p.relative_to(root).with_suffix('').as_posix() for p in (root/'Namaqualand'/'Meshes').rglob('*.uasset')}
 opt=u.GLTFExportOptions()
 opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
 opt.texture_image_format=u.GLTFTextureImageFormat.NONE
 opt.export_vertex_colors=True
 opt.use_mesh_quantization=False
 info=json.loads((out/"lod.json").read_text()) if (out/"lod.json").exists() else {}
 for key,r in s['meshes'].items():
  if '/NN/' not in key or key in info:continue
  lp_path=key[6:].replace('/NN/','/LP/').replace('_NN','_LP')
  lpk=lookup[(root/(lp_path+'.uasset')).as_posix().lower()]
  nn=u.EditorAssetLibrary.load_asset(key)
  low=u.EditorAssetLibrary.load_asset(lpk)
  if not nn or not low:raise RuntimeError('missing asset '+key)
  record=info[key]=dict(lp=lpk,materials=[asset(slot.material_interface) for slot in low.static_materials],slots=[str(slot.material_slot_name) for slot in low.static_materials],
                         low_triangles=[low.get_num_triangles(i) for i in range(low.get_num_lods())],
                         fallback_triangles=[nn.get_num_triangles(i) for i in range(nn.get_num_lods())],
                         nanite_triangles=nn.get_num_nanite_triangles(),nanite_vertices=nn.get_num_nanite_vertices(),
                         bounds=[xyz(low.get_bounds().origin),xyz(low.get_bounds().box_extent)])
  print('LODS',r['name'],record['nanite_triangles'],record['fallback_triangles'],record['low_triangles'])
  for i,t in enumerate(record['low_triangles']):
   op=out/'lod'/str(i)
   op.mkdir(exist_ok=True,parents=True)
   path=op/(r['name']+'.glb')
   if path.exists() and path.stat().st_size>100:continue
   opt.default_level_of_detail=i
   result=u.GLTFExporter.export_to_gltf(low,str(path),opt,set())
   print('LOW',i,low.get_name(),path.stat().st_size if path.exists() else 'missing')
  (out/'lod.json').write_text(json.dumps(info,indent=2))
 print('FINISHED',len(info))
try:run()
except Exception:
 (w/'qa/LodsError.txt').write_text(traceback.format_exc());raise
