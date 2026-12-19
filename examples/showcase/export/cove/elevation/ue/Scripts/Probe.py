import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w.parent/'lab/elevation'
def run():
 level=u.get_editor_subsystem(u.LevelEditorSubsystem)
 assert level.load_level('/Game/Smugglers_cove/scenes/SC_demo_scene')
 L=u.get_editor_subsystem(u.LandscapeEditorSubsystem)
 a=L.get_landscapes()[0]
 print('LANDSCAPE',a)
 print('ITERATORS',[k for k in dir(u) if 'Iterator' in k or 'get_objects' in k])
 print('LAYERS',a.get_edit_layers())
 print('LAYERAPI', [n for n in dir(a.get_edit_layers()[0]) if any(t in n for t in ('brush','name','height','alpha','visible'))])
 print('LANDSCAPEAPI',[n for n in dir(a) if any(t in n for t in ('layer','height','texture','target','collision'))])
 print('LANDSCAPEL',[n for n in dir(L) if any(t in n for t in ('layer','height','texture','target','collision'))])
 for cls in (u.LandscapeComponent,u.LandscapeHeightfieldCollisionComponent):
  cc=a.get_components_by_class(cls)
  print('CC',len(cc),cls,[n for n in dir(cc[0]) if any(t in n for t in ('layer','height','texture','target','collision','bounds'))])
  for c in cc[:3]:
   print('SECT',c.get_name(),c.get_world_location(),u.SystemLibrary.get_component_bounds(c))
 print('TRACES', [n for n in dir(u.SystemLibrary) if 'trace' in n])
 world=u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
 for x,y in [(0,0),(171,416),(-8,165),(-37,403),(127,16),(156,-52),(-277,71),(-239,82),(-230,42),(-269,23),(1,88),(14,105),(326,172),(-271,-256),(-445,-120)]:
  hit=u.SystemLibrary.line_trace_single(world,u.Vector(x*100,y*100,20000),u.Vector(x*100,y*100,-20000),u.TraceTypeQuery.TRACE_TYPE_QUERY1,True,[],u.DrawDebugTrace.NONE,True)
  if hit:print('HIT',x,y,hit.to_tuple()[:10])
  else:print('NOHIT',x,y)
 if hasattr(u,'ObjectIterator'):
  for t in u.ObjectIterator(u.Texture2D):
   if 'SC_demo_scene' not in t.get_path_name():continue
   print('TEXTURE',t.get_path_name(),t.blueprint_get_size_x(),t.blueprint_get_size_y(),t.get_editor_property('lod_group'))
   if t.blueprint_get_size_x()<128:continue
   task=u.AssetExportTask();task.object=t;task.automated=True;task.prompt=False;task.replace_identical=True
   path=out/(t.get_name()+'.png');task.filename=str(path);task.exporter=u.TextureExporterPNG()
   ok=u.Exporter.run_asset_export_task(task);print('EXPORT',t.get_name(),ok)
try:run()
except Exception:
 (w/'qa/ProbeError.txt').write_text(traceback.format_exc());raise
