"""Combine independent UE exports and audit them against the saved level."""
from pathlib import Path
import math,collections,struct,base64,json,re,array
from collections import Counter
d=Path('lab')
s=json.loads((d/'layout.json').read_text())
raw=Path('ue/Content/Smugglers_cove/scenes/SC_demo_scene.umap').read_bytes()
desc={k.decode():base64.b64decode(b) for k,b in re.findall(rb':PersistentLevel\.(StaticMeshActor_\d+),/Script/Engine.StaticMeshActor,([A-Za-z0-9+/=]+)',raw)}
counts=Counter()
cats=Counter()
def rotate_vec(v,q):
 x,y,z=v;a,b,c,w=q
 dx=2*(b*z-c*y);dy=2*(c*x-a*z);dz=2*(a*y-b*x)
 return [x+w*dx+b*dz-c*dy,y+w*dy+c*dx-a*dz,z+w*dz+a*dy-b*dx]
def bounds(rec,tf):
 origin,half=rec['bounds'];q=tf['q'];sc=tf['s'];p=tf['p']
 center=[n+t for n,t in zip(p,rotate_vec([n*t for n,t in zip(origin,sc)],q))]
 e=list(zip(*[rotate_vec([extent*sc[i] if j==i else 0 for j in range(3)],q) for i,extent in enumerate(half)]))
 return [center,[sum(abs(t) for t in col) for col in e]]
def readglb(path):
 with path.open('rb') as f:
  magic,ver,size,jlen,js=struct.unpack('<4sIII4s',f.read(20));assert magic==b'glTF' and ver==2 and size==path.stat().st_size
  data=json.loads(f.read(jlen));segments=data['meshes'][0]['primitives']
  tri=0;verts=0;slots=[]
  for seg in segments:
   fields=seg['attributes']
   assert 'POSITION' in fields and 'NORMAL' in fields and 'TEXCOORD_0' in fields
   tri+=data['accessors'][seg['indices']]['count']//3
   verts+=data['accessors'][fields['POSITION']]['count']
   slots.append(seg.get('material'))
  return dict(triangles=tri,vertices=verts,slots=slots,bytes=size)
section_slots=json.loads((d/'section_slots.json').read_text()) if (d/'section_slots.json').exists() else {}
stats={}
for p in (d/'stats').glob('*.json'):
 record=json.loads(p.read_text());key=record['key'];mesh=record['mesh']
 stats[key]=readglb(d/'glb'/(mesh['name']+'.glb'))
 assert stats[key]['triangles']==mesh['lod_triangles'][mesh['selected_lod']],(key,stats[key],mesh)
 primitives=stats[key]['slots']
 assert primitives==list(range(len(primitives))) or primitives==[None]
 slots=mesh['slots']
 if 'primitive_slots' not in mesh:
  if len(slots)==len(primitives):
   mesh['primitive_slots']=list(range(len(slots)))
  else:
   mesh['primitive_slots']=sorted(slot for slot,count in section_slots[mesh['name']] if count)
 assert len(mesh['primitive_slots'])==len(primitives),(key,mesh)
 assert all(0<=idx<len(slots) for idx in mesh['primitive_slots'])
 mesh['primitive_materials']=[mesh['materials'][i] for i in mesh['primitive_slots']]
 s['meshes'][key]=mesh;s['materials'].update(record['materials'])
for path in sorted((d/'dense').glob('*.json')):
 rec=json.loads(path.read_text())
 name=rec['mesh']['name']
 g=readglb(path.with_suffix('.glb'))
 assert g['triangles']==rec['mesh']['triangles'] and len(g['slots'])==len(rec['mesh']['primitive_slots'])
 row=s['meshes'][rec['key']]
 row['dense']={k: rec['mesh'][k] for k in ('triangles','primitive_slots')}
 row['dense']['glb']='dense/'+name+'.glb'
 row['dense']['primitive_materials']=[row['materials'][i] for i in row['dense']['primitive_slots']]
 print('denser fallback',name,g['triangles'],row['dense']['primitive_slots'])
empty=[]
for a in s['actors']:
 if a['cls']!='StaticMeshActor':continue
 data=desc[a['name']]
 stored=struct.pack('<3d',*a['p'])
 assert stored in data
 assert ((stored*2 in data)==(a['mesh'] is None)),a['name']
 k=a['mesh']
 if k is None:empty.append(a['name']);a['visible']=False;continue
 if k=='/Engine/BasicShapes/Plane':
  s['meshes'][k].update(bounds=[[0,0,0],[50,50,0]],slots=['Plane'],materials=a['overrides'],triangles=2,primitive_slots=[0],primitive_materials=a['overrides'])
  s['water']=dict(plane=a['name'],z=a['p'][2],material=a['overrides'][0]);cats['ocean']+=1
 else:cats[k.split('/')[4]]+=1
 counts[k]+=1
 rec=s['meshes'][k]
 if rec.get('bounds'):
  a['bounds']=bounds(rec,a)
  a['materials']=[a['overrides'][i] if i<len(a['overrides']) and a['overrides'][i] else m for i,m in enumerate(rec['materials'])]
  a['primitive_materials']=[a['materials'][i] for i in rec['primitive_slots']]
b=(d/'instances.bin').read_bytes()
total=0
for batch in s['instances']:
 k=batch['mesh'];counts[k]+=batch['count'];cats['foliage']+=batch['count']
 assert batch['byte_offset']==total*40
 rec=s['meshes'][k]
 if 'materials' in rec:batch['materials']=[batch['overrides'][i] if i<len(batch['overrides']) and batch['overrides'][i] else m for i,m in enumerate(rec['materials'])]
 if 'primitive_slots' in rec:batch['primitive_materials']=[batch['materials'][i] for i in rec['primitive_slots']]
 for n in range(batch['count']):
  vals=struct.unpack_from('<10f',b,total*40);assert all(math.isfinite(x) for x in vals)
  assert abs(sum(v*v for v in vals[3:7])-1)<1e-4
  total+=1
assert len(b)==total*40 and total==463
assert len(empty)==45 and len(desc)==210 and len(s['meshes'])==58
height=array.array('H',(d/'terrain/merged.r16').read_bytes());assert len(height)==1017*1017
terrain=json.loads((d/'terrain/terrain.json').read_text())
assert len(terrain['layers'])==1 and terrain['resolution']==[1017,1017]
for tar in terrain['targets']:assert (d/('terrain/merged_'+tar+'.r8')).stat().st_size==len(height)
weights=[(d/('terrain/merged_'+t+'.r8')).read_bytes() for t in terrain['targets']]
sums=Counter(map(sum,zip(*weights)))
assert set(sums)<={254,255,256},sums
print('weight sums',sums.most_common(5))
s['terrain']={k:terrain[k] for k in ('p','scale','resolution','component_size_quads','targets')}
s['terrain'].update(height='terrain/merged.r16',
                    encoding='little-endian uint16, X fastest, Z = p.z + (h - 32768) * scale.z / 128',
                    weights={name:'terrain/merged_'+name+'.r8' for name in terrain['targets']})

print('z',[(n-32768)*100/128+100 for n in [min(height),max(height)]])
print('placed',cats,'empty',len(empty),'mesh keys',len(s['meshes']),'exported',len(stats))
missing=[k for k in s['meshes'] if k.startswith('/Game/') and k not in stats]
report=dict(placements=counts,categories=cats,meshes=stats,source_empty=empty,missing=missing,
            unique_triangles=sum(r['triangles'] for r in stats.values()),
            expanded_triangles=sum(r['triangles']*counts[k] for k,r in stats.items()))
archive=json.loads((d/'source_stats.json').read_text())
report['source_triangles']=sum(v['NaniteTriangles'] or v['Triangles'] for v in archive.values())
report['source_expanded_triangles']=sum((v['NaniteTriangles'] or v['Triangles'])*v['instances'] for v in archive.values())
report['terrain_triangles']=2*1016**2
print('source',report['source_triangles'],report['source_expanded_triangles'])
print('totals',report['unique_triangles'],report['expanded_triangles'],'remaining',len(missing))
(d/'report.json').write_text(json.dumps(report,indent=2))
(d/('scene_partial.json' if missing else 'scene.json')).write_text(json.dumps(s,indent=2))
