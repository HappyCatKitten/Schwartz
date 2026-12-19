import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w/'lab'/'terrain'
out.mkdir(exist_ok=True,parents=True)
def get(obj,name):
 try:return obj.get_editor_property(name)
 except:return getattr(obj,name,None)
def xyz(v):return [v.x,v.y,v.z]
def run():
 level=u.get_editor_subsystem(u.LevelEditorSubsystem)
 assert level.load_level('/Game/Namaqualand/Levels/Showcase')
 L=u.get_editor_subsystem(u.LandscapeEditorSubsystem)
 a=L.get_landscapes()[0]
 pos=a.get_actor_location()
 R=L.get_landscape_resolution(a)
 o={'p':xyz(pos),'scale':xyz(a.get_actor_scale3d()),'resolution':[R.x,R.y],'bounds':str(a.get_loaded_bounds()),'components':[],'component_size_quads':a.component_size_quads}
 print('LANDSCAPE',o)
 for c in a.get_components_by_class(u.LandscapeComponent):
  o['components'].append(xyz(c.get_world_location()))
 layers=a.get_edit_layers()
 print('LAYERS',layers)
 names=list(map(str,a.get_target_layer_names()))
 print('TARGETS', names)
 o['targets']=names
 editnames=[]
 for layer in layers:
  print('LAYER',layer, [name for name in dir(layer) if 'name' in name])
  for attr in ('get_layer_name','layer_name','name','get_name'):
   x=get(layer,attr)
   if x is not None:
    name=str(x() if callable(x) else x)
    if name and name!='None':
     print('LAYERNAME',name);editnames.append(name);break
 o['layers']=editnames
 for idx,name in enumerate(editnames):
  tag='merged' if name=='' else 'edit_'+str(idx)
  try:
   L.export_heightmap_to_file(a,name,str(out/(tag+'.r16')))
   print('HEIGHT',name,(out/(tag+'.r16')).stat().st_size)
  except Exception as e:print('HEIGHTFAIL',name,e)
  for n in names:
   try:
    f=out/(tag+'_'+re.sub('[^0-9a-zA-Z]','_',n)+'.r8')
    L.export_weightmap_to_file(a,name,n,str(f))
    print('WEIGHT',name,n,f.stat().st_size)
   except Exception as e:print('WEIGHTFAIL',name,n,e)
 (out/'terrain.json').write_text(json.dumps(o,indent=2))
try:run()
except Exception:
 (w/'qa/TerrainError.txt').write_text(traceback.format_exc());raise
