from index_hero import parse_glb,values
from pathlib import Path
import math,json
out={}
for path in sorted(Path('lab/hero_indexed').glob('*.glb')):
 d,b=parse_glb(path)
 raw,ref=parse_glb(Path('lab/hero')/path.name)
 tris=verts=0
 for a,r in zip(d['meshes'][0]['primitives'],raw['meshes'][0]['primitives'],strict=True):
  assert a.get('material')==r.get('material')
  i=values(d,b,a['indices']);j=values(raw,ref,r['indices']);assert len(i)==len(j)
  for key,dim in [('POSITION',3),('TEXCOORD_0',2)]:
   x=values(d,b,a['attributes'][key]);y=values(raw,ref,r['attributes'][key])
   assert all(x[dim*p:dim*(p+1)]==y[dim*q:dim*(q+1)] for p,q in zip(i,j,strict=True))
  t=values(d,b,a['attributes']['TANGENT']);n=values(d,b,a['attributes']['NORMAL'])
  assert max(i)*4<len(t)
  for p in range(len(t)//4):
   x,y,z,w=t[p*4:p*4+4]
   assert abs(1-(x*x+y*y+z*z))<1e-4 and abs(w)==1
   assert abs(x*n[p*3]+y*n[p*3+1]+z*n[p*3+2])<0.003
  tris+=len(i)//3;verts+=len(n)//3
 out[path.stem]=dict(vertices=verts,triangles=tris,size=path.stat().st_size)
 print(path.name,out[path.stem])
Path('lab/hero_indexed.json').write_text(json.dumps(out,indent=2))
