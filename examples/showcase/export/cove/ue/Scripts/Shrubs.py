"""Generate optional denser fallback meshes for the shrubs, retaining the original CC0 assets unchanged."""
import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w/'lab'; dst=out/'dense'
def run():
 dst.mkdir(exist_ok=True)
 se=u.get_default_object(u.StaticMeshEditorSubsystem)
 opt=u.GLTFExportOptions()
 opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
 opt.texture_image_format=u.GLTFTextureImageFormat.NONE
 opt.export_vertex_colors=True
 opt.use_mesh_quantization=False
 print('FALLBACK',dir(u.NaniteFallbackTarget))
 for f in sorted((out/'stats').glob('SM_island_shrub_*.json')):
  m=json.loads(f.read_text());mesh=u.EditorAssetLibrary.load_asset(m['key'])
  lod=m['mesh']['selected_lod']
  target={'01':12300,'02':18400,'03':17800}[f.stem[-2:]]
  ns=se.get_nanite_settings(mesh)
  print('SETTINGS',ns.fallback_target,ns.fallback_percent_triangles,ns.fallback_relative_error)
  ns.fallback_target=u.NaniteFallbackTarget.PERCENT_TRIANGLES
  ns.fallback_percent_triangles=target/m['mesh']['nanite_triangles']
  ns.fallback_relative_error=0.
  mesh.set_editor_property('nanite_settings',ns)
  tris=mesh.get_num_triangles(lod)
  n=mesh.get_num_sections(lod);print('MSECTION',f.stem,n,tris)
  rec=[]
  for i in range(n):
   slot=se.get_lod_material_slot(mesh,lod,i)
   tri=len(u.ProceduralMeshLibrary.get_section_from_static_mesh(mesh,lod,i)[1])//3
   rec.append([slot,tri])
  print('SLOTS',f.stem,rec)
  assert sum(t for _,t in rec)==tris
  m['mesh'].update(triangles=tris,lod_triangles=[tris],primitive_slots=sorted(slot for slot,t in rec if t),section_triangles=rec)
  path=dst/(f.stem+'.glb')
  result=u.GLTFExporter.export_to_gltf(mesh,str(path),opt,set())
  print('GLB',f.stem,path.stat().st_size)
  (dst/f.name).write_text(json.dumps(m,indent=2))
try:run()
except Exception:
 (w/'qa/ShrubsError.txt').write_text(traceback.format_exc());raise
