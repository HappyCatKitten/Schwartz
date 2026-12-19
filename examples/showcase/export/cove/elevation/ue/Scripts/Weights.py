import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w.parent/'lab/elevation'
def run():
 level=u.get_editor_subsystem(u.LevelEditorSubsystem)
 assert level.load_level('/Game/Smugglers_cove/scenes/SC_demo_scene')
 L=u.get_editor_subsystem(u.LandscapeEditorSubsystem)
 a=L.get_landscapes()[0]
 names=list(map(str,a.get_target_layer_names()))
 print('TARGET',names)
 rows=[]
 for c in a.get_components_by_class(u.LandscapeComponent):
  pos=c.get_world_location()
  info=dict(id=c.get_name(),x=round(pos.x/100),y=round(pos.y/100),samples=[])
  for k in ('weightmap_textures','weightmap_layer_allocations','material_instances','weightmap_scale_bias'):
   try:
    obj=c.get_editor_property(k);info[k]=str(obj)
   except Exception as e:
    if len(rows)==0:print('ATTR',k,e)
  try:
   mat=c.get_material(0)
   info['material']=mat.get_name()
   info['textures']={str(v.parameter_info.name):v.parameter_value.get_name() if v.parameter_value else None for v in mat.get_editor_property('texture_parameter_values')}
   info['vectors']={str(v.parameter_info.name):str(v.parameter_value) for v in mat.get_editor_property('vector_parameter_values')}
  except Exception as e:
   if len(rows)==0:print('MAT',e)
  samples=[(i,j)for i in range(1,127,11) for j in range(1,127,11)]
  for i,j in samples:
   loc=u.Vector(pos.x+i*100,pos.y+j*100,pos.z)
   vals=[round(c.editor_get_paint_layer_weight_by_name_at_location(loc,n)*255) for n in names]
   info['samples'].append([i,j,*vals])
  rows.append(info)
  print('WEIGHTROW',len(rows),info['id'],info['x'],info['y'],info['samples'][0],info.get('textures'))
  if len(rows)%8==0:(out/'weights.json').write_text(json.dumps(dict(names=names,rows=rows)))
 print('FINISHED',len(rows))
try:run()
except Exception:
 (w/'qa/WeightsError.txt').write_text(traceback.format_exc());raise
