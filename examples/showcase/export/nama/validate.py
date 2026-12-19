from pathlib import Path
import array, math, collections, struct, statistics, json
d=Path('lab')
s=json.loads((d/'scene.json').read_text())
b=(d/'instances.bin').read_bytes()
seen=collections.Counter()
for a in s['actors']:
 if a['cls']=='StaticMeshActor':seen[a['mesh']]+=1
h=array.array('H',(d/'terrain/edit_0.r16').read_bytes())
dz=[];total=0
for obj in s['instances']:
 seen[obj['mesh']]+=obj['count']
 assert obj['byte_offset']==total*40
 for i in range(obj['count']):
  vals=struct.unpack_from('<10f',b,40*total)
  assert all(math.isfinite(v) for v in vals)
  assert abs(1-sum(q*q for q in vals[3:7]))<1e-4
  x,y,z=vals[:3];total+=1
  X=(x+6300)/25;Y=(y+9450)/25
  if 0<=X<504 and 0<=Y<630 and '/Foliage/' in obj['mesh']:
   A=int(X);B=int(Y);U=X-A;V=Y-B;p=B*505+A
   elev=((h[p]*(1-U)+h[p+1]*U)*(1-V)+(h[p+505]*(1-U)+h[p+506]*U)*V-32768)*25/128+100
   dz.append(abs(elev-z))
assert len(b)==total*40
assert total==33689
print('Batches,instances,placements,mesh count',len(s['instances']),total,sum(seen.values()),len(seen))
print('Terrain check',len(dz),'vegetation. Median and 90 percentile distance (cm)',statistics.median(dz),statistics.quantiles(dz,n=10)[-1])
print('cameras',[(a['label'],round(a['settings']['field_of_view'],2)) for a in s['actors'] if a['cls']=='CineCameraActor'])
print('mesh MAT slots',len(s['materials']))
missing=[];tri={};verts={};meshes={};tt=0
for k,m in s['meshes'].items():
 p=d/'glb'/(m['name']+'.glb')
 if not p.exists():missing.append(m['name']);continue
 with p.open('rb') as f:
  magic,version,size,jlen,js=struct.unpack('<4sIII4s',f.read(20))
  assert magic==b'glTF' and version==2 and size==p.stat().st_size
  data=json.loads(f.read(jlen));primitives=data['meshes'][0]['primitives']
  meshes[k]=dict(triangles=0,vertices=0,materials=[a.get('name') for a in data.get('materials',[])])
  for prim in primitives:
   assert 'POSITION' in prim['attributes'] and 'NORMAL' in prim['attributes'] and 'TEXCOORD_0' in prim['attributes']
   n=data['accessors'][prim['indices']]['count']//3
   meshes[k]['triangles']+=n;meshes[k]['vertices']+=data['accessors'][prim['attributes']['POSITION']]['count']
   tt+=n*seen[k]
print('Missing',len(missing),missing[:4]);print('GLB triangles',sum(v['triangles'] for v in meshes.values()),'verts',sum(v['vertices'] for v in meshes.values()),'instanced',tt)
print('Most repeated',[(s['meshes'][k]['name'],n,meshes.get(k,{}).get('triangles')) for k,n in seen.most_common(5)])
(d/'report.json').write_text(json.dumps(dict(placements=seen,meshes=meshes,missing=missing,expanded_triangles=tt),indent=2))
