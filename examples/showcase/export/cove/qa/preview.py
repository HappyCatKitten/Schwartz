"""Coarse geometric camera study for the imported level. Flat identification colors only."""
from pathlib import Path
import ctypes as c,json,struct,sys,math,array
D=Path('lab');W,H=(576,324);step=2
lib=c.CDLL(str(Path('qa/preview.so').absolute()))
F=lambda x:(c.c_float*len(x))(*x)
S=json.load(open(D/'scene.json'))
def rgb(name,slot):
 if '/terrain/' in name:return (127,116,95)
 if '/ships/' in name:
  if 'sail' in slot.lower():return (247,230,182)
  if 'rigging' in slot.lower():return (64,47,38)
  return (118,76,45)
 if '/foliage/' in name:
  if 'bark' in slot.lower():return (94,69,38)
  return (62,102,38)
 if '/structures/' in name:
  if 'fort' in name:return (187,165,129)
  return (105,75,47)
 return (118,88,57)
g={}
for k,m in S['meshes'].items():
 p=D/'glb'/(m['name']+'.glb')
 rec=D/'stats'/(m['name']+'.json')
 if not p.exists() or not rec.exists():continue
 rec=json.loads(rec.read_text())['mesh']
 b=p.read_bytes();n=struct.unpack_from('<I',b,12)[0];doc=json.loads(b[20:20+n]);start=28+n
 def accessor(i):
  a=doc['accessors'][i];v=doc['bufferViews'][a['bufferView']]
  return a['count'],a['componentType'],b[start+v.get('byteOffset',0)+a.get('byteOffset',0):start+v.get('byteOffset',0)+v['byteLength']]
 prims=[]
 for pr in doc['meshes'][0]['primitives']:
  vc,vt,pp=accessor(pr['attributes']['POSITION'])
  nc,nt,norm=accessor(pr['attributes']['NORMAL'])
  ic,it,ix=accessor(pr['indices'])
  assert vt==nt==5126 and nc==vc
  slot=rec['slots'][m['primitive_slots'][len(prims)]]
  prims.append(((vc,ic,it,pp,norm,ix),rgb(k,slot)))
 g[k]=prims
draw=[]
for a in S['actors']:
 if a['cls']=='StaticMeshActor' and a['visible'] and a['mesh'] in g:
  draw.extend((m,F([*a['p'],*a['q'],*a['s'],*col]))for m,col in g[a['mesh']])
b=(D/'instances.bin').read_bytes()
for batch in S['instances']:
 if batch['mesh'] not in g:continue
 for j in range(batch['count']):
  tf=struct.unpack_from('<10f',b,batch['byte_offset']+j*40)
  draw.extend((m,F([*tf,*col])) for m,col in g[batch['mesh']])
r=D/'terrain'
ht=(r/'merged.r16').read_bytes();weights=b''.join((r/('merged_'+q+'.r8')).read_bytes() for q in ['coast','sand','cliff','ocean','grass'])
cam=json.loads(Path(sys.argv[1] if len(sys.argv)>1 else 'qa/shots.json').read_text())

for num,v in enumerate(cam):
 lib.start(W,H,F([*v['eye'],*v['forward'],v['fov']]))
 lib.terrain(ht,weights,step)
 for args,tf in draw:lib.mesh(*args,tf)
 buf=c.create_string_buffer(W*H*3);lib.pixels(buf)
 Path('qa/view%02d.ppm'%num).write_bytes(('P6\n%d %d\n255\n'%(W,H)).encode()+buf.raw)
 print(num,v['label'],flush=True)
