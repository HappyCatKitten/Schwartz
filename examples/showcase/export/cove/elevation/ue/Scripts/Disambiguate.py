import os,json,unreal as u,traceback,re
from pathlib import Path
w=Path(os.environ['W'])
out=w.parent/'lab/elevation'
def run():
 level=u.get_editor_subsystem(u.LevelEditorSubsystem)
 assert level.load_level('/Game/Smugglers_cove/scenes/SC_demo_scene')
 L=u.get_editor_subsystem(u.LandscapeEditorSubsystem)
 a=L.get_landscapes()[0]
 components={c.get_name():c for c in a.get_components_by_class(u.LandscapeComponent)}
 ans={}
 for q in json.loads((out/'queries.json').read_text()):
  c=components[q['id']]
  origin=c.get_world_location()
  values=[]
  for p in q['picks']:
   point=u.Vector(origin.x+(p%128)*100,origin.y+(p//128)*100,origin.z)
   values.append(round(c.editor_get_paint_layer_weight_by_name_at_location(point,q['name'])*255))
  ans[q['key']]=values
 (out/'answers.json').write_text(json.dumps(ans))
 print('ANSWERS',len(ans))
try:run()
except Exception:
 (w/'qa/DisambiguateError.txt').write_text(traceback.format_exc());raise
