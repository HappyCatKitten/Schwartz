"""Cross-check transforms and world bounds against original UE actor descriptors.
Check GLB binary integrity only after full extraction.
"""
import base64,collections,struct,array,json,math,sys,re,statistics
from pathlib import Path
assert sys.byteorder=='little'
lab=Path('lab')
s=json.loads((lab/'scene.json').read_text())
raw=Path('ue/Content/Smugglers_cove/scenes/SC_demo_scene.umap').read_bytes()
descs={k.decode():base64.b64decode(b) for k,b in re.findall(rb':PersistentLevel\.(StaticMeshActor_\d+),/Script/Engine.StaticMeshActor,([A-Za-z0-9+/=]+)',raw)}
qerr=[];berr=[]
for a in s['actors']:
 if a['cls']!='StaticMeshActor':continue
 data=descs[a['name']]
 i=data.index(struct.pack('<3d',*a['p']))
 vals=struct.unpack_from('<16d',data,i-32)
 qerr.append(max(abs(x-y) for x,y in zip([*a['q'],*a['p'],*a['s']],vals)))
 if a.get('mesh'):
  ext=[x-h for x,h in zip(*a['bounds'])]+[x+h for x,h in zip(*a['bounds'])]
 else:
  assert not a['visible']
  ext=a['p']*2
 berr.append(max(abs(x-y) for x,y in zip(ext,vals[10:])))
assert len(qerr)==len(berr)==210 and max(qerr)<1e-8 and max(berr)<1e-5
print('descriptor transforms',len(qerr),max(qerr),'max bounds error (cm)',max(berr))
report={'descriptor_transforms':len(qerr),'max_transform_error':max(qerr),'max_bounds_error_cm':max(berr)}
prims=0;verts=0;maxnorm=0;checks=0;total_bytes=0
def check(path,rec):
 global prims,verts,maxnorm,checks,total_bytes
 raw=path.read_bytes()
 magic,ver,n,njs=struct.unpack_from('<4sIII',raw)
 assert magic==b'glTF' and ver==2 and n==len(raw)
 d=json.loads(raw[20:20+njs])
 size,tag=struct.unpack_from('<I4s',raw,20+njs)
 data=memoryview(raw)[28+njs:]
 assert tag==b'BIN\x00' and len(data)==size
 def buf(index):
  a=d['accessors'][index];v=d['bufferViews'][a['bufferView']]
  typ={5126:'f',5125:'I',5123:'H',5121:'B'}[a['componentType']]
  width={'VEC4':4,'VEC3':3,'VEC2':2,'SCALAR':1}[a['type']]
  row=width*struct.calcsize(typ)
  assert v.get('byteStride',row)==row
  off=v.get('byteOffset',0)+a.get('byteOffset',0)
  top=off+a['count']*row
  assert top<=v.get('byteOffset',0)+v['byteLength']<=len(data)
  return data[off:top].cast(typ)
 tri=0;slots=[]
 for seg in d['meshes'][0]['primitives']:
  assert seg.get('mode',4)==4
  a=seg['attributes'];p=buf(a['POSITION']);nm=buf(a['NORMAL']);uv=buf(a['TEXCOORD_0'])
  ids=buf(seg['indices']);vc=len(p)//3
  assert len(ids)%3==0 and max(ids)<vc and min(ids)>=0
  assert len(nm)==len(p)==3*vc and len(uv)==2*vc
  assert all(map(math.isfinite,p)) and all(map(math.isfinite,nm)) and all(map(math.isfinite,uv))
  maxnorm=max(maxnorm,max(abs(math.sqrt(x*x+y*y+z*z)-1.) for x,y,z in zip(nm[::3],nm[1::3],nm[2::3])))
  tri+=len(ids)//3;verts+=vc;prims+=1;slots.append(len(ids)//3)
 assert tri==rec['triangles'] and len(slots)==len(rec['primitive_slots'])
 checks+=1;total_bytes+=len(raw)
for k,mesh in s['meshes'].items():
 if not k.startswith('/Game/'):continue
 check(lab/'glb'/(mesh['name']+'.glb'),mesh)
 if 'dense' in mesh:check(lab/mesh['dense']['glb'],mesh['dense'])
assert checks>=57
print('GLB files',checks, 'primitives',prims, 'vertices',verts,'max unit normal error',maxnorm,'total bytes',total_bytes)
report.update(glb_files=checks,primitive_count=prims,vertex_count=verts,max_normal_error=maxnorm,glb_bytes=total_bytes)
h=array.array('H',(lab/s['terrain']['height']).read_bytes())
def z(x,y):
 x=508+x*.01;y=508+y*.01
 i,j=int(x),int(y);tx,ty=x-i,y-j
 assert 0<=i<1016 and 0<=j<1016
 v=sum((h[(j+b)*1017+i+a]-32768)*wx*wy for a,wx in enumerate((1-tx,tx))for b,wy in enumerate((1-ty,ty)))
 return 100+v*100/128
b=(lab/'instances.bin').read_bytes()
gaps=[abs(hz-z(x,y))for x,y,hz,*other in struct.iter_unpack('<10f',b)]
assert len(gaps)==463 and statistics.median(gaps)<10
print('foliage',len(gaps),'median absolute terrain gap (cm)',statistics.median(gaps))
report.update(foliage=len(gaps),median_foliage_gap_cm=statistics.median(gaps))
(lab/'validation.json').write_text(json.dumps(report,indent=2))
