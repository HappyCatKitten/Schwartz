"""Optional regression comparison against another verified Lower Sector lab."""
from pathlib import Path
import json
import re
import struct
import sys
from validate import require, validate

def clean(path):
    # Unreal includes transient memory addresses when converting editor structs to strings.
    return json.loads(re.sub(r' \(0x[0-9a-fA-F]+\)', '', path.read_text()))

def geometry(raw):
    length = struct.unpack_from('<I', raw, 12)[0]
    doc = json.loads(raw[20:20+length])
    data = memoryview(raw)[28+length:]
    # Alignment gaps in the binary chunk can differ without changing any glTF data.
    spans = [(v.get('byteOffset', 0), v['byteLength']) for v in doc['bufferViews']]
    return doc, [data[start:start+size] for start, size in spans]

def compare(a, b):
    validate(a)
    validate(b)
    for name in ('scene.json', 'cameras.json'):
        require(clean(a/name) == clean(b/name), f'Changed entries in {name}')
    padding = []
    for path in sorted((a/'glb').glob('*.glb')):
        left = path.read_bytes()
        right = (b/'glb'/path.name).read_bytes()
        if left != right:
            require(geometry(left) == geometry(right), f'Changed geometry in {path.name}')
            padding.append(path.name)
    for path in sorted((a/'decals').glob('*.tga')):
        require(path.read_bytes() == (b/'decals'/path.name).read_bytes(), path.name)
    print('All actor, mesh, material, camera, geometry and decal data agree.')
    if padding:
        print(f'{len(padding)} GLBs differ outside the glTF buffer views.')

if __name__ == '__main__':
    compare(Path(sys.argv[1]), Path(sys.argv[2]))
