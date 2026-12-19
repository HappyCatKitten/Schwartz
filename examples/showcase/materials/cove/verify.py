#!/usr/bin/env python3
"""Offline verification of the released Cove source maps and browser texture arrays."""
from hashlib import sha256
from pathlib import Path
import argparse
import json
import numpy as np
from PIL import Image
from cook import SOURCES, ROOT, OVERRIDES
from recipe import make_index


def check(ok, message):
    if not ok:
        raise ValueError(message)


def verify_inputs():
    manifest = json.loads((ROOT/'ue_sources.json').read_text())['maps']
    direct = {v for f in SOURCES.values() for v in f.values() if isinstance(v,str)}
    links = {v['url']:v for f in SOURCES.values() for v in f.values() if isinstance(v,dict)}
    check(direct == {entry['file'] for entry in manifest.values()},'UE manifest mismatch')
    for key,entry in manifest.items():
        local = OVERRIDES/entry['file']
        check(sha256(local.read_bytes()).hexdigest()==entry['sha256'],f'UE map changed {key}')
    for url,entry in links.items():
        check(url.startswith('https://dl.polyhaven.org/file/ph-assets/'),url)
        check(entry['size']>0 and len(entry['md5'])==32,url)
    print(f'Checked {len(direct)} project maps and {len(links)} download records')


def verify_scene(path, index):
    scene = json.loads(path.read_text())
    refs = [p.rsplit('/',1)[1] for mesh in scene['meshes'].values() for p in mesh['primitive_materials']]
    missing = set(refs) - set(index['materials']) - {index['water']['material']}
    check(not missing,f'Unmapped mesh materials {sorted(missing)}')
    check(index['landscape']['fields'] == scene['terrain']['targets'],'Incorrect terrain layer order')
    print(f"Checked {len(refs)} material assignments on {len(scene['meshes'])} meshes and all five landscape fields")


def verify_arrays(dst, scene_path):
    stats = json.loads((dst/'receipts.json').read_text())
    check(stats.keys()==SOURCES.keys(),'Incomplete receipts')
    for profile,(directory,size) in enumerate(((dst,1024),(dst/'compact',512))):
        index = json.loads((directory/'index.json').read_text())
        check(index==make_index(size),f'Incorrect {size} index')
        if scene_path and profile==0:
            verify_scene(scene_path,index)
        total = count = 0
        cutouts = {}
        for layer in index['layers']:
            key = layer.get('field',layer['material'])
            receipt = stats[key]
            signature = sha256(json.dumps(SOURCES[key],sort_keys=True).encode()).hexdigest()
            check(signature==receipt['signature'],f'Stale input selection for {key}')
            amount = 0
            for j,channel in enumerate(('a','b','c')):
                path = directory/layer[channel]
                data = path.read_bytes()
                check(sha256(data).hexdigest()==receipt['sha256'][profile*3+j],f'Image changed {path}')
                with Image.open(path) as image:
                    check(image.size==(size,size) and image.format=='WEBP',f'Unexpected format {path}')
                    rgba = np.asarray(image.convert('RGBA'))
                alpha = rgba[:,:,3]
                check(alpha.min()>=1,f'Invalid data alpha {path}')
                if channel=='c':
                    if layer['hasCutout']:
                        ratio = float(np.mean(alpha>255*layer['alphaCutoff']))
                        check(0<ratio<1,f'No cutout contrast {path}')
                        cutouts[layer['index']] = round(ratio,4)
                    else:
                        check(alpha.min()==255,f'Unexpected opacity {path}')
                    check(bool(rgba[:,:,:3].max())==layer['hasSubsurface'],f'Invalid transmission {path}')
                amount += len(data)
                count += 1
            check(amount==receipt['bytes'][profile],f'Unexpected file size for {key}')
            total += amount
        print(f'{size}px : {count} WebPs, {total} bytes. Alpha test coverage {cutouts}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT)
    parser.add_argument('--scene',type=Path)
    args = parser.parse_args()
    verify_inputs()
    verify_arrays(args.out,args.scene)
