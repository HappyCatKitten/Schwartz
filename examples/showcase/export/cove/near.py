"""Audit the new render fallback and publish it independently from the base geometry."""
from pathlib import Path
import math
import json
import struct
import sys
import hashlib

root=Path(__file__).resolve().parent
lab=root/'lab'

def check(name):
    targets=json.loads((root/'near-targets.json').read_text())
    target=targets[name]
    key='/Game/Smugglers_cove/meshes/terrain/'+name
    scene=json.loads((lab/'scene.json').read_text())
    original=scene['meshes'][key]
    path=lab/'near'/(name+'.glb')
    temp=root/'qa'/(name+'.glb')
    source=path if path.exists() else temp
    raw=source.read_bytes()
    magic,version,length,jslen,jstag=struct.unpack_from('<4sIII4s',raw)
    assert magic==b'glTF' and version==2 and length==len(raw) and jstag==b'JSON'
    doc=json.loads(raw[20:20+jslen])
    blen,btag=struct.unpack_from('<I4s',raw,20+jslen)
    data=memoryview(raw)[28+jslen:]
    assert blen==len(data) and btag==b'BIN\0'
    assert len(doc['meshes'])==1 and not doc.get('images')
    [prim]=doc['meshes'][0]['primitives']
    assert prim.get('mode',4)==4
    def read(index):
        a=doc['accessors'][index]
        view=doc['bufferViews'][a['bufferView']]
        off=view.get('byteOffset',0)+a.get('byteOffset',0)
        typ={5126:'f',5125:'I',5123:'H',5121:'B'}[a['componentType']]
        size={'VEC4':4,'VEC3':3,'VEC2':2,'SCALAR':1}[a['type']]*struct.calcsize(typ)
        assert view.get('byteStride',size)==size
        end=off+a['count']*size
        assert end<=view.get('byteOffset',0)+view['byteLength']<=len(data)
        return data[off:end].cast(typ)
    attrs=prim['attributes']
    pos=read(attrs['POSITION']);nm=read(attrs['NORMAL']);uv=read(attrs['TEXCOORD_0'])
    indices=read(prim['indices'])
    assert all(map(math.isfinite,pos)) and all(map(math.isfinite,nm)) and all(map(math.isfinite,uv))
    vertices=len(pos)//3
    assert len(pos)==len(nm)==3*vertices and len(uv)==2*vertices
    assert min(indices)>=0 and max(indices)<vertices
    triangles=len(indices)//3
    assert triangles*3==len(indices) and target*.94<=triangles<=target*1.06
    assert len(original['slots'])==1 and triangles>original['triangles']
    bounds=[[fn(pos[i::3]) for i in range(3)] for fn in (min,max)]
    uv_range=[[fn(uv[i::2]) for i in range(2)] for fn in (min,max)]
    assert all(a<b for a,b in zip(*bounds)) and all(a<b for a,b in zip(*uv_range))
    record=dict(name=name,glb='near/'+path.name,bytes=len(raw),sha256=hashlib.sha256(raw).hexdigest(),
                triangles=triangles,vertices=vertices,target=target,default_triangles=original['triangles'],
                nanite_triangles=original['nanite_triangles'],materials=original['materials'],
                slots=original['slots'],primitive_slots=[0],primitive_materials=original['materials'],bounds_m=bounds,uv0_range=uv_range,
                attributes=sorted(attrs))
    index=lab/'near.json'
    meta=json.loads(index.read_text()) if index.exists() else {}
    meta[key]=record
    total=sum(x['triangles'] for x in meta.values())
    assert total<=1000000, total
    if source==temp:temp.replace(path)
    tmp=index.with_suffix('.tmp')
    tmp.write_text(json.dumps(meta,indent=2))
    tmp.replace(index)
    print(f"{name} {original['triangles']} -> {triangles} triangles. Total {total:,} across {len(meta)} detailed variants.",flush=True)
if __name__=='__main__':
    check(sys.argv[1])
