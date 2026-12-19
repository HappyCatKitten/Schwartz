from pathlib import Path
import array, math, collections, struct, statistics, json
d=Path('lab')
s=json.loads((d/'scene.json').read_text())
r=json.loads((d/'report.json').read_text())
L=json.loads((d/'lod.json').read_text())
a=json.loads((d/'hero.json').read_text()) if (d/'hero.json').exists() else {}
def glb(p):
 with p.open('rb') as f:
  magic,version,size,jlen,js=struct.unpack('<4sIII4s',f.read(20))
  assert magic==b'glTF' and version==2 and size==p.stat().st_size
  data=json.loads(f.read(jlen));primitives=data['meshes'][0]['primitives']
  meshes=dict(triangles=0,vertices=0,slots=[],uv=True,tangent=True,color=True)
  for prim in primitives:
   assert 'POSITION' in prim['attributes'] and 'NORMAL' in prim['attributes']
   n=data['accessors'][prim['indices']]['count']//3
   meshes['triangles']+=n;meshes['vertices']+=data['accessors'][prim['attributes']['POSITION']]['count']
   meshes['slots'].append(prim.get('material'))
   for attr,k in [('TEXCOORD_0','uv'),('TANGENT','tangent'),('COLOR_0','color')]:
    meshes[k] &= attr in prim['attributes']
  return meshes
stats={};total=collections.Counter();e=[]
for k,v in L.items():
 name=s['meshes'][k]['name']
 f=name+'.glb';n=r['placements'][k]
 row=stats[k]={}
 imp=v['slots'][-1].startswith('MID_M_Impostor')
 for i,t in enumerate(v['low_triangles']):
  p=d/'lod'/str(i)/f
  g=glb(p)
  if g['triangles']!=t:e.append((name,i,t,g['triangles']))
  g['usable']=g['uv'] and not (imp and i==len(v['low_triangles'])-1)
  row['lod/'+str(i)]=g
  total['lods']+=1
  total['usable']+=g['usable']
 row['glb']=glb(d/'glb'/f);row['glb']['usable']=True
 if k in a:
  g=glb(d/'hero_indexed'/f);g['usable']=True
  row['hero_indexed']=g
  if g['triangles']!=a[k]['triangles']:e.append((name,'source',a[k]['triangles'],g['triangles']))
 chosen=[q['triangles']for q in row.values() if q['usable']]
 total['min']+=min(chosen);total['min_expanded']+=min(chosen)*n
 total['lod0']+=row['lod/0']['triangles'];total['lod0_expanded']+=row['lod/0']['triangles']*n
 total['nanite']+=v['nanite_triangles'];total['nanite_expanded']+=v['nanite_triangles']*n
 total['max']+=max(chosen);total['max_expanded']+=max(chosen)*n
print('lods',len(L),'hero',len(a),total,'mismatches',len(e),e[:4])
if len(L)==98:(d/'lod_report.json').write_text(json.dumps(stats,indent=2))
