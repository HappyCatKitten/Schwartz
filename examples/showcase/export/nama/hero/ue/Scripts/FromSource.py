import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w.parent/'lab'/'hero'
out.mkdir(exist_ok=True,parents=True)
def run():
 s=json.loads((out.parent/'scene.json').read_text())
 root=w/'ue'/'Content'
 opt=u.GLTFExportOptions()
 opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
 opt.texture_image_format=u.GLTFTextureImageFormat.NONE
 opt.export_vertex_colors=True
 opt.use_mesh_quantization=False
 info=json.loads((w.parent/"lab"/"hero.json").read_text()) if (w.parent/"lab"/"hero.json").exists() else {}
 sub=u.get_editor_subsystem(u.StaticMeshEditorSubsystem)
 for key,r in sorted(s['meshes'].items(),key=lambda x:'quiver_tree' not in x[0]):
  if '/NN/' not in key:continue
  if not (root/(key[6:]+'.uasset')).exists():continue
  path=out/(r['name']+'.glb')
  if path.exists() and path.stat().st_size>100:continue
  obj=u.EditorAssetLibrary.load_asset(key)
  initial=obj.get_num_triangles(0)
  nano=obj.get_num_nanite_triangles()
  print('SOURCE',key,initial,nano)
  desc=obj.get_static_mesh_description(0)
  mesh=u.StaticMesh()
  mesh.set_editor_property('static_materials',obj.static_materials)
  mesh.build_from_static_mesh_descriptions([desc],False,True)
  obj=mesh
  new=obj.get_num_triangles(0)
  print('QUALITY',key,new)
  if new<3 or new==initial:raise RuntimeError("no source geometry")
  result=u.GLTFExporter.export_to_gltf(obj,str(path),opt,set())
  print('HERO',key,path.stat().st_size if path.exists() else 'missing')
  info[key]=dict(fallback=initial,source_nanite=nano,triangles=new)
  (out.parent/'hero.json').write_text(json.dumps(info,indent=2))
 print('FINISHED',len(info))
try:run()
except Exception:
 (w/'qa/Error.txt').write_text(traceback.format_exc());raise
