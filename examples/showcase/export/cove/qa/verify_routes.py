"""Conservative distances against static and painted bounding boxes, landscape cells and the ocean."""
from pathlib import Path
import math,json,array,struct,functools
root=Path(__file__).absolute().parents[1]
d=root/'lab'
s=json.loads((d/'scene.json').read_text())
b=(d/'instances.bin').read_bytes()
h=array.array('H',(d/'terrain/merged.r16').read_bytes())
water=s['water']['z']/100
def rotate(v,q):
 x,y,z=v;a,b,c,w=q
 dx=2*(b*z-c*y);dy=2*(c*x-a*z);dz=2*(a*y-b*x)
 return [x+w*dx+b*dz-c*dy,y+w*dy+c*dx-a*dz,z+w*dz+a*dy-b*dx]
obb=[]
def add(name,k,p,q,scale):
 origin,half=s['meshes'][k]['bounds']
 center=[(n+v)*.01 for n,v in zip(p,rotate([a*c for a,c in zip(origin,scale)],q))]
 axes=[rotate(vec,q) for vec in [(1,0,0),(0,1,0),(0,0,1)]]
 extent=[abs(a*c)*.01 for a,c in zip(half,scale)]
 r=math.hypot(*extent)
 obb.append((name,*center,r,axes,extent))
for a in s['actors']:
 k=a.get('mesh')
 if not k or not k.startswith('/Game/'):continue
 add(a['label'],k,a['p'],a['q'],a['s'])
for batch in s['instances']:
 k=batch['mesh']
 for n in range(batch['count']):
  v=struct.unpack_from('<10f',b,batch['byte_offset']+n*40)
  add(k.split('/')[-1]+'_'+str(n),k,v[:3],v[3:7],v[7:])
assert len(obb)==627,len(obb)
@functools.lru_cache(maxsize=16384)
def high(x,y):
 off=y*1017+x
 return 1+(max(h[off],h[off+1],h[off+1017],h[off+1018])-32768)/128
def check(p,R=8):
 x,y,z=p
 x0=x+508;y0=y+508
 water_above=z-water
 nearest=min(R,water_above)
 name='ocean' if nearest<R else 'clear'
 for label,cx,cy,cz,r,axes,extent in obb:
  dx=x-cx;dy=y-cy;dz=z-cz
  if dx*dx+dy*dy+dz*dz>=(r+nearest)**2:continue
  dist=math.sqrt(sum(max(0,abs(dx*a+dy*b+dz*c)-e)**2 for (a,b,c),e in zip(axes,extent)))
  if dist<nearest:nearest=dist;name=label
 for j in range(max(0,math.floor(y0-nearest)),min(1016,math.ceil(y0+nearest))):
  dy=max(0,abs(j+.5-y0)-.5)
  for i in range(max(0,math.floor(x0-nearest)),min(1016,math.ceil(x0+nearest))):
   dx=max(0,abs(i+.5-x0)-.5)
   dist=math.hypot(dx,dy,max(0,z-high(i,j)))
   if dist<nearest:nearest=dist;name='landscape'
 return nearest,name
def interpolate(knots,u):
 a,c,b=knots
 return [(1-u)**2*x+2*u*(1-u)*y+u*u*z for x,y,z in zip(a,c,b)]
def validate():
 tracks=json.loads((root/'qa/routes.json').read_text())['tracks']
 shots=json.loads((root/'qa/shots.json').read_text())
 assert len(shots)==len(tracks)==12
 for track,shot in zip(tracks,shots):
  assert track['hero']==shot
  spline=track['eye_bezier']
  for key in ('eye','target'):
   assert math.dist(interpolate(track[key+'_bezier'],.5),shot[key])<1e-6
  vmax=2*max(math.dist(spline[0],spline[1]),math.dist(spline[1],spline[2]))
  n=max(100,math.ceil(vmax/.15))
  closest,subject=min(check(interpolate(spline,k/n))for k in range(n+1))
  bound=closest-vmax/(2*n)
  print(track['label'],round(bound,3),subject)
  assert bound>1 and bound+1e-4>=track['camera_clearance_m'],track
if __name__=='__main__':validate()
