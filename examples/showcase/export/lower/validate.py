"""Verify the scene and the glTF UV sets consumed by the Lower Sector cooker."""
import collections
import json
import math
from pathlib import Path
import struct
import sys

def require(test, message):
    if not test:
        raise ValueError(message)

def inspect_glb(path, mesh):
    raw = path.read_bytes()
    magic, version, size, js_size, tag = struct.unpack_from('<4sIII4s', raw)
    require((magic, version, size, tag) == (b'glTF', 2, len(raw), b'JSON'), path)
    doc = json.loads(raw[20:20+js_size])
    [model] = doc['meshes']
    [prim] = model['primitives']
    required = {'POSITION','NORMAL','TANGENT','TEXCOORD_0','TEXCOORD_1'}
    require(required.issubset(prim['attributes']), f'Missing attributes in {path.name}')
    count = doc['accessors'][prim['indices']]['count']
    require(count == 3 * mesh['triangles'], f'Triangle mismatch in {path.name}')
    return count // 3

def validate(root):
    scene = json.loads((root / 'scene.json').read_text())
    cameras = json.loads((root / 'cameras.json').read_text())
    actors = scene['actors']
    objects = [a for a in actors if a['cls'] == 'StaticMeshActor']
    decals = [a for a in actors if a['cls'] == 'DecalActor']
    lenses = [a for a in actors if a['cls'] == 'CineCameraActor']
    require(len(actors) == len({a['name'] for a in actors}) == 1431, 'Actor set changed')
    require((len(objects), len(decals), len(lenses)) == (1353, 51, 2), 'Unexpected actor counts')
    require(len(scene['meshes']) == 93 and len(scene['materials']) == 55, 'Missing scene mesh or material')
    require({a['label'] for a in objects if not a['mesh']} == {'Hose1','Hose2','Hose3','Hose4'}, 'Unexpected empty mesh')
    for actor in actors:
        require(all(math.isfinite(v) for key in ('p','q','s') for v in actor[key]), actor['name'])
        require(abs(math.hypot(*actor['q']) - 1) < 1e-5, actor['name'])
    for actor in objects:
        if actor['mesh']:
            require(actor['mesh'] in scene['meshes'], actor['name'])
            require(actor['materials'] and all(k in scene['materials'] for k in actor['materials']), actor['name'])
    for actor in decals:
        require(actor['material'] in scene['materials'], actor['name'])
    for actor in lenses:
        lens = cameras[actor['name']]
        require(min(lens['sensor_width'],lens['sensor_height'],lens['current_focal_length']) > 0, actor['name'])
    sector = {k:m for k,m in scene['meshes'].items() if k.startswith('/Game/LS_Mod/')}
    expected = {m['name']+'.glb' for m in sector.values()}
    require(len(expected) == 90 and expected == {p.name for p in (root/'glb').glob('*.glb')}, 'Unexpected GLB set')
    triangles = sum(inspect_glb(root/'glb'/(m['name']+'.glb'), m) for m in sector.values())
    require(triangles == 58926, 'Unexpected triangle count')
    images = list((root/'decals').glob('*.tga'))
    require(len(images) == 13, 'Missing decal images')
    for path in images:
        with path.open('rb') as f:
            head = f.read(18)
        width, height, bits = struct.unpack_from('<HHB',head,12)
        require(width and height and bits in (8,24,32) and head[2] == 2, path.name)
        require(path.stat().st_size >= 18 + head[0] + width*height*(bits//8),path.name)
    print(f'Validated {len(actors)} actors, {len(expected)} GLBs, {triangles:,} triangles, '
          f'{len(scene["materials"])} materials, {len(images)} decal images, {len(lenses)} cameras.')

if __name__ == '__main__':
    validate(Path(sys.argv[1] if len(sys.argv)>1 else 'lab'))
