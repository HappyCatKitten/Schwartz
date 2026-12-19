"""Reindex source-model GLBs, retaining normals, UVs and UV seams. Build a tangent frame per indexed vertex."""
from pathlib import Path
import math, struct, json, array, sys
def parse_glb(path):
 with path.open('rb') as f:
  magic,version,size,jlen,js=struct.unpack('<4sIII4s',f.read(20))
  assert magic==b'glTF' and version==2 and size==path.stat().st_size
  obj=json.loads(f.read(jlen)); n,t=struct.unpack('<I4s',f.read(8))
  assert t==b'BIN\0'
  data=f.read(n)
  assert len(data)==n
 return obj,data
def values(obj,data,index):
 a=obj['accessors'][index];v=obj['bufferViews'][a['bufferView']]
 assert 'byteStride' not in v
 off=v.get('byteOffset',0)+a.get('byteOffset',0)
 fmt={5125:'I',5126:'f',5123:'H'}[a['componentType']]
 return memoryview(data)[off:off+v['byteLength']].cast(fmt)
def normal(v,default=(0.,1.,0.)):
 x,y,z=v;n=math.sqrt(x*x+y*y+z*z)
 return (x/n,y/n,z/n) if n>1e-14 else default
def bake(path,target):
 obj,data=parse_glb(path)
 attrs=obj['accessors'];views=obj['bufferViews'];out=bytearray();new_views=[];new_attrs=[];origin=final=triangles=0
 def acc(vals,ty,component,source=None):
  size=len(out)
  out.extend(vals.tobytes());end=len(out)
  while len(out)%4:out.append(0)
  new_views.append(dict(buffer=0,byteOffset=size,byteLength=end-size,target=34963 if ty=='SCALAR' else 34962))
  n=len(vals)//{'SCALAR':1,'VEC3':3,'VEC4':4,'VEC2':2}[ty]
  row=dict(bufferView=len(new_views)-1,count=n,type=ty,componentType=component)
  if source is not None:
   a=attrs[source]
   row.update(min=a['min'],max=a['max'])
  new_attrs.append(row); return len(new_attrs)-1
 for prim in obj['meshes'][0]['primitives']:
  attr=prim['attributes'];pos,norm,uv=[values(obj,data,attr[k]) for k in ('POSITION','NORMAL','TEXCOORD_0')]
  ids=values(obj,data,prim['indices'])
  origin+=len(pos)//3;triangles+=len(ids)//3
  P=array.array('f');N=array.array('f');UV=array.array('f');T=array.array('f');I=array.array('I')
  keys={};sums=[]
  for t in range(0,len(ids),3):
   a,b,c=ids[t:t+3]
   ax,ay,az=pos[3*a:3*a+3];au,av=uv[2*a:2*a+2]
   dx=pos[3*b]-ax;dy=pos[3*b+1]-ay;dz=pos[3*b+2]-az;du=uv[2*b]-au;dv=uv[2*b+1]-av
   ex=pos[3*c]-ax;ey=pos[3*c+1]-ay;ez=pos[3*c+2]-az;eu=uv[2*c]-au;ev=uv[2*c+1]-av
   det=du*ev-dv*eu
   gx,gy,gz=normal((dy*ez-dz*ey,dz*ex-dx*ez,dx*ey-dy*ex))
   sign=-1. if det<0 else 1.
   tx,ty,tz=normal(((dx*ev-ex*dv)*sign,(dy*ev-ey*dv)*sign,(dz*ev-ez*dv)*sign), (0.,0.,0.))
   for j in (a,b,c):
    x,y,z=pos[j*3:j*3+3];nx,ny,nz=normal(norm[j*3:j*3+3],(gx,gy,gz));u,v=uv[j*2:j*2+2]
    h=sign if nx*gx+ny*gy+nz*gz>=0 else -sign
    key=(x,y,z,nx,ny,nz,u,v,h)
    idx=keys.get(key)
    if idx is None:
     idx=len(keys);keys[key]=idx;P.extend((x,y,z));N.extend((nx,ny,nz));UV.extend((u,v))
     sums.append([tx,ty,tz,h])
    else:
     acc_t=sums[idx];acc_t[0]+=tx;acc_t[1]+=ty;acc_t[2]+=tz
    I.append(idx)
  for i,(tx,ty,tz,h) in enumerate(sums):
   nx,ny,nz=N[i*3:i*3+3];dot=nx*tx+ny*ty+nz*tz
   fallback=normal((-ny,nx,0.)) if abs(nz)<0.8 else normal((nz,0.,-nx))
   tangent=normal((tx-dot*nx,ty-dot*ny,tz-dot*nz),fallback)
   assert abs(nx*tangent[0]+ny*tangent[1]+nz*tangent[2])<2e-3
   T.extend((*tangent,h))
  final+=len(keys)
  if len(keys)<65535:prim['indices']=acc(array.array('H',I),'SCALAR',5123)
  else:prim['indices']=acc(I,'SCALAR',5125)
  prim['attributes']=dict(POSITION=acc(P,'VEC3',5126,attr['POSITION']),NORMAL=acc(N,'VEC3',5126),TANGENT=acc(T,'VEC4',5126),TEXCOORD_0=acc(UV,'VEC2',5126))
 obj['buffers']=[dict(byteLength=len(out))];obj['bufferViews']=new_views;obj['accessors']=new_attrs
 text=json.dumps(obj,ensure_ascii=True,separators=(',',':')).encode('ascii')
 text+=b' '*(-len(text)%4)
 with target.with_suffix('.tmp').open('wb') as f:
  f.write(struct.pack('<4sIII4s',b'glTF',2,28+len(out)+len(text),len(text),b'JSON'));f.write(text)
  f.write(struct.pack('<I4s',len(out),b'BIN\0'));f.write(out)
 target.with_suffix('.tmp').replace(target)
 print(target.name,'triangles',triangles,'vertices',origin,'->',final,'bytes',path.stat().st_size,'->',target.stat().st_size,flush=True)
if __name__=='__main__':
 assert sys.byteorder=='little'
 d=Path('lab/hero_indexed');d.mkdir(exist_ok=True)
 for p in sorted(Path('lab/hero').glob('*.glb'),key=lambda x:('quiver_tree' not in x.name,x.name)):
  if not (d/p.name).exists():bake(p,d/p.name)
