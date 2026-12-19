#!/usr/bin/env python3
"""Build full and compact WebGL texture arrays for Poly Haven's Smuggler's Cove."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
import json
import cv2
import numpy as np
from discover import ROOT
from recipe import make_index, SUBSURFACE
from fetch_asset import fetch
from pixels import reduce, norm, pack, srgb_to_lin, lin_to_srgb, dilate_edges, write_webp

SOURCES = json.loads((ROOT/'sources.json').read_text())
OVERRIDES = ROOT/'overrides'


def load(source):
    if isinstance(source, dict):
        data = fetch(source)
    else:
        data = (OVERRIDES/source).read_bytes()
        manifest = json.loads((ROOT/'ue_sources.json').read_text())
        rec = manifest['maps'][source.removesuffix('.png')]
        if sha256(data).hexdigest()!=rec['sha256']:
            raise ValueError(f'Corrupt UE map {source}')
    raw = cv2.imdecode(np.frombuffer(data,dtype=np.uint8),cv2.IMREAD_UNCHANGED)
    if raw is None:
        raise ValueError(f'Invalid image {source}')
    if raw.ndim==3:
        raw = cv2.cvtColor(raw,cv2.COLOR_BGRA2RGBA if raw.shape[2]==4 else cv2.COLOR_BGR2RGB)
    if raw.shape[:2]!=(1024,1024):
        raw = cv2.resize(raw,(1024,1024),interpolation=cv2.INTER_LINEAR)
    return norm(raw)


def channel(a,k=0):
    return a if a.ndim==2 else a[:,:,k]


def read_maps(layer,files):
    name = layer['name']
    data = {k:load(source) for k,source in files.items()}
    rgb = srgb_to_lin(data['diff'][:,:,:3])
    h,w,_ = rgb.shape
    alpha = np.ones((h,w),np.float32)
    if 'alpha' in data:
        alpha = channel(data['alpha'])
        if not (alpha.max()>0.34 and alpha.min()<0.33):
            raise ValueError(f'Unexpected cutout range for {name}')
        rgb = dilate_edges(rgb,alpha)
    if 'arm' in data:
        ao = channel(data['arm'],0)
        roughness = channel(data['arm'],1)
        metallic = channel(data['arm'],2)
    elif 'mr' in data:
        ao = np.ones_like(alpha)
        metallic = channel(data['mr'],0)
        roughness = channel(data['mr'],1)
    else:
        ao = channel(data['ao']) if 'ao' in data else np.ones_like(alpha)
        roughness = channel(data['rough']) if 'rough' in data else np.full_like(alpha,0.5)
        metallic = np.zeros_like(alpha)
    if 'nor_dx' in data:
        normal = data['nor_dx'][:,:,:3]*2.0 - 1.0
    else:
        normal = np.zeros_like(rgb)
        normal[:,:,2] = 1.0
    subsurface = np.zeros_like(rgb)
    if name in SUBSURFACE:
        tint,gain = SUBSURFACE[name]
        mask = data['mask']
        if tint is None:
            # Island leaves use a dedicated sRGB subsurface texture.
            subsurface = srgb_to_lin(mask[:,:,:3])*gain
        else:
            subsurface = (rgb + np.array(tint,np.float32))*channel(mask)[:,:,None]*gain
    return rgb,ao,normal,roughness,metallic,subsurface,alpha


def encode(dest,size,layer,fields):
    rgb,ao,normal,roughness,metallic,subsurface,alpha = fields
    a = np.empty((size,size,4),np.uint8)
    a[:,:,:3] = pack(lin_to_srgb(reduce(rgb,size)))
    a[:,:,3] = pack(reduce(ao,size),6)
    b = np.empty_like(a)
    vec = reduce(normal,size)
    length = np.maximum(np.sqrt(np.einsum('ijk,ijk->ij',vec,vec)),1.0e-5)
    b[:,:,:2] = pack(vec[:,:,:2] / length[:,:,None] * 0.5 + 0.5,7)
    b[:,:,2] = pack(reduce(roughness,size),6)
    b[:,:,3] = pack(reduce(metallic,size))
    c = np.empty_like(a)
    c[:,:,:3] = pack(reduce(subsurface,size))
    c[:,:,3] = pack(reduce(alpha,size))
    return [write_webp(dest / layer['a'],a,92),
            write_webp(dest / layer['b'],b),
            write_webp(dest / layer['c'],c)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT)
    parser.add_argument('--jobs',type=int,default=2)
    parser.add_argument('--resume',action='store_true',help='Keep already-verified layers')
    options = parser.parse_args()
    cv2.setNumThreads(1)
    profiles = [(options.out,1024),(options.out/'compact',512)]
    for dest,size in profiles:
        dest.mkdir(exist_ok=True,parents=True)
        index = make_index(size)
        (dest/'index.json').write_text(json.dumps(index,indent=2)+'\n')
    receipts = options.out/'receipts.json'
    stats = json.loads(receipts.read_text()) if options.resume and receipts.exists() else {}

    def queue():
        for layer in index['layers']:
            key = layer.get('field',layer['material'])
            files = SOURCES[key]
            signature=sha256(json.dumps(files,sort_keys=True).encode()).hexdigest()
            if key in stats and stats[key].get('signature')==signature:
                images = [dest/layer[k] for dest,_ in profiles for k in ('a','b','c')]
                if all(p.is_file() for p in images) and stats[key]['sha256']==[sha256(p.read_bytes()).hexdigest() for p in images]:
                    continue
            missing = [s for s in files.values() if isinstance(s,str) and not (OVERRIDES/s).is_file()]
            if missing:
                raise FileNotFoundError(missing[0])
            yield layer,key,files

    def process(job):
        layer,key,files = job
        fields = read_maps(layer,files)
        sizes = [sum(encode(dest,size,layer,fields)) for dest,size in profiles]
        hashes = [sha256((dest/layer[k]).read_bytes()).hexdigest() for dest,_ in profiles for k in ('a','b','c')]
        signature=sha256(json.dumps(files,sort_keys=True).encode()).hexdigest()
        return layer['index'],key,dict(bytes=sizes,sha256=hashes,signature=signature)

    with ThreadPoolExecutor(max_workers=options.jobs) as pool:
        for i,k,result in pool.map(process,queue()):
            stats[k] = result
            print(f"{i:2d} {k:<34}",result['bytes'],flush=True)
            receipts.write_text(json.dumps(stats,indent=2,sort_keys=True)+'\n')
    print('Packed',len(stats),'of',len(index['layers']),'profiles total',
          np.sum([v['bytes'] for v in stats.values()],axis=0),flush=True)


if __name__ == '__main__':
    main()
