#!/usr/bin/env python3
"""Cook only Namaqualand's referenced Poly Haven maps and exported UE masks."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import io
import json
import math

import cv2
import numpy as np
from PIL import Image

from discover import ROOT, SCENE, layers
from fetch_asset import verify
from gather import RAW

OVERFLOW = ROOT / 'overrides'
SOURCES = json.loads((ROOT / 'sources.json').read_text())
SWITCHES = json.loads((ROOT / 'switches.json').read_text())


def make_index(size: int, archival: bool) -> dict:
    mats = {k.split('/')[-1]:v for k,v in json.loads(SCENE.read_text())['materials'].items()}
    output = dict(version=1, source='Poly Haven • Namaqualand (CC0)',
                  origin='top-left', normalConvention='DirectX', alphaMin=1,
                  sizes={'a':size, 'b':size, 'c':size},
                  channels={'a':['baseR_srgb', 'baseG_srgb', 'baseB_srgb', 'occlusion'],
                            'b':['normalX_dx', 'normalY_dx', 'roughness', 'metallic'],
                            'c':['displacement', 'tintMask', 'translucency', 'opacity']},
                  archival=archival, layers=[], materials={},
                  baked=['colorAdjustments','tint','normalIntensity','roughness','occlusion','metallic'],
                  landscape=dict(layers=[0,1,2,3],material='MI_Landscape_01a_Showcase',
                                 gridMeters=0.25, originUEMeters=[-63,-63],
                                 variationMap='variation_noise.webp', variationScale=[0.005,0.0425,0.04],
                                 variationIntensity=0.8),
                  fog=dict(file='fog_mask.webp',material='MI_Fog_Card_01a',
                           scalar=mats['MI_Fog_Card_01a']['scalar'],
                           vector=mats['MI_Fog_Card_01a']['vector']))
    for i, (name, material) in enumerate(layers()):
        record = mats[material]
        flags = SWITCHES[material]
        foliage = i >= 23
        ground = i < 4
        prefix = f'L{i+1} ' if ground else ''
        parameters = {k.removeprefix(prefix):round(val,7) for k,val in record['scalar'].items()
                      if k.startswith(prefix) and k != 'RefractionDepthBias'}
        vectors = {k.removeprefix(prefix):[round(v,7) for v in val] for k,val in record['vector'].items()
                   if k.startswith(prefix)}
        layer = dict(index=i,name=name,material=material,
                     a=f'a{i}.webp',b=f'b{i}.webp',c=f'c{i}.webp',
                     hasMask=any(p.endswith('_tint_mask_4k') for p in record['texture_paths']),
                     hasEmission=False, emissionGain=0.0, hasCutout=foliage, twoSided=foliage,
                     hasDisplacement='Displacement' in SOURCES[name],
                     alphaCutoff=flags['alphaCutoff'] if foliage else 0,
                     uvScale=[parameters.get('Tiling Scale',1.0)]*2,
                     subsurfaceGain=parameters.get('SS Multiply',1) if flags.get('Use SS?',False) else 0,
                     subsurfacePower=parameters.get('SS Mask Power',1),
                     parameters=parameters, vectors=vectors, switches=flags)
        if ground:
            layer['repeatsPerMeter'] = round(4*layer['uvScale'][0], 6)
        else:
            output['materials'][material] = i
        output['layers'].append(layer)
    return output


def decode(path: Path) -> np.ndarray:
    im = cv2.imread(str(path), cv2.IMREAD_UNCHANGED)
    if im is None or im.dtype not in (np.uint8,np.uint16):
        raise ValueError(f'Could not decode {path}')
    if im.ndim == 3:
        im = cv2.cvtColor(im,cv2.COLOR_BGRA2RGBA if im.shape[2]==4 else cv2.COLOR_BGR2RGB)
    return im


def reduce(im: np.ndarray, size: int) -> np.ndarray:
    if im.shape[0] == im.shape[1] == size:
        return im
    if im.shape[0] % size or im.shape[1] % size:
        raise ValueError(f'Expected integer downsampling ratio for {im.shape}')
    return cv2.resize(im,(size,size),interpolation=cv2.INTER_AREA)


def norm(src: np.ndarray) -> np.ndarray:
    return src.astype(np.float32) * (1.0 / np.iinfo(src.dtype).max)


def pack(src: np.ndarray, bits: int = 8) -> np.ndarray:
    levels = (1 << bits) - 1
    val = np.rint(np.clip(src, 0.0, 1.0) * levels)
    if bits < 8:
        val = np.rint(val * (255.0 / levels))
    return val.astype(np.uint8)


def srgb_to_lin(src):
    return np.where(src <= 0.04045, src/12.92, ((src+0.055)/1.055)**2.4)


def lin_to_srgb(src):
    t = np.clip(src,0,1)
    return np.where(t <= 0.0031308, t*12.92, 1.055*t**(1.0/2.4)-0.055)


def shift_hue(c, turns):
    # UE HueShift rotates linear RGB about the neutral-gray axis.
    t = turns * 2.0 * math.pi
    if not t:
        return c
    s = math.sin(t) / math.sqrt(3.0)
    co = math.cos(t)
    v = (1.0 - co) / 3.0
    return cv2.transform(c,np.array([[co+v,v-s,v+s],[v+s,co+v,v-s],[v-s,v+s,co+v]],np.float32))


def adjust(src, mask, layer):
    params, vec = layer['parameters'],layer['vectors']
    h,s,b,p = vec.get('Base Colour Adjustments',[0,1,1,1])
    rgb = srgb_to_lin(src)
    if layer['switches'].get('Tint?',False):
        if layer['twoSided']:
            tinted = shift_hue(rgb,params.get('Tint Hue Shift',0)/10.0)
            rgb = rgb + (tinted-rgb)*mask[:,:,None]
        else:
            # General materials use a white default tint mask.
            rgb *= np.array(vec['Tint'][:3],np.float32)
    rgb = shift_hue(rgb, h / 10.0)
    if s != 1.0:
        luma = rgb @ np.array([0.3,0.59,0.11],np.float32)
        rgb = luma[:,:,None] + (rgb - luma[:,:,None])*s
    rgb = np.maximum(0,rgb*b)
    return rgb**p if p != 1.0 else rgb


def dilate_edges(rgb, alpha):
    # WebP chroma filtering and mip generation need valid colors immediately
    # outside a cutout. Fill a 16 px border with the nearest visible texel.
    empty = (alpha < 0.22).astype(np.uint8)
    distance, labels = cv2.distanceTransformWithLabels(
        empty,cv2.DIST_L2,5,labelType=cv2.DIST_LABEL_PIXEL)
    valid = empty==0
    if not valid.any():
        raise ValueError('Completely transparent layer')
    copy = (empty>0)&(distance<=16.0)
    values = rgb[valid]
    rgb[copy] = values[labels[copy]-1]
    return rgb


def read_source(name, key):
    record = SOURCES[name][key]
    path = RAW / Path(record['url']).name
    if not verify(path.read_bytes(),record):
        raise ValueError(f'Unexpected file content {path.name}')
    return decode(path)


def scalar_map(source, size):
    if source.ndim == 3:
        source = source[:,:,0]
    return norm(reduce(source,size))


def write_webp(path: Path, rgba, quality=100) -> int:
    if rgba.ndim == 3 and rgba.shape[2] == 4:
        np.maximum(rgba[:,:,3],1,out=rgba[:,:,3])
    stream = io.BytesIO()
    lossless = quality == 100
    Image.fromarray(rgba).save(stream,'WEBP',method=4,exact=True,lossless=lossless,
                               quality=55 if lossless else quality)
    data = stream.getvalue()
    with Image.open(io.BytesIO(data)) as decoded:
        mode = 'L' if rgba.ndim==2 else 'RGBA' if rgba.shape[2]==4 else 'RGB'
        other = np.asarray(decoded.convert(mode))
        if lossless and not np.array_equal(other,rgba):
            raise ValueError(f'Lossless verification failed: {path.name}')
        if mode=='RGBA' and not np.array_equal(other[:,:,3],rgba[:,:,3]):
            raise ValueError(f'Data-alpha verification failed: {path.name}')
    tmp = path.with_suffix('.tmp')
    tmp.write_bytes(data)
    tmp.replace(path)
    return len(data)


def cook_one(layer, dest, size, archival):
    name = layer['name']
    foliage = layer['twoSided']
    parameters = layer['parameters']
    diffuse = read_source(name,'Diffuse')
    arm = norm(reduce(read_source(name,'arm'),size))
    normal_rgb = norm(reduce(read_source(name,'nor_dx'),size))
    if diffuse.shape[:2] != (1024,1024):
        raise ValueError(f'Unexpected diffuse size {name}')
    if foliage:
        if 'Alpha' in SOURCES[name]:
            alpha = scalar_map(read_source(name,'Alpha'),1024)
        else:
            alpha = scalar_map(decode(OVERFLOW / f'T_{name}_diff_4k_alpha.png'),1024)
        if diffuse.shape[2] != 4 or np.mean(np.abs(norm(diffuse[:,:,3])-alpha)) > 0.025:
            raise ValueError(f'Mismatched opacity and diffuse {name}')
    else:
        alpha = np.ones((1024,1024),np.float32)
    mask = np.zeros_like(alpha)
    if layer['hasMask']:
        mask = scalar_map(decode(OVERFLOW / f'T_{name}_tint_mask_4k.png'),1024)
    elif layer['switches'].get('Tint?', False):
        mask.fill(1.0)
    base = adjust(norm(diffuse[:,:,:3]),mask,layer)
    if foliage:
        base = dilate_edges(base,alpha)
    a = np.empty((size,size,4),np.uint8)
    a[:,:,:3] = pack(lin_to_srgb(reduce(base,size)))
    ao = (arm[:,:,0] * parameters.get('AO Multiply',1.0)) ** parameters.get('AO Power',1.0)
    a[:,:,3] = pack(ao,8 if archival else 6)
    a_size = write_webp(dest / layer['a'],a,100 if archival else 92)

    vec = normal_rgb*2-1
    # Equivalent to the master's FlattenNormal(1-NormalIntensity).
    intensity = parameters.get('Normal Intensity',1.0)
    vec[:,:,2] = vec[:,:,2]*intensity+(1.0-intensity)
    vec[:,:,:2] *= intensity
    length = np.maximum(np.sqrt(np.einsum('ijk,ijk->ij',vec,vec)),1.0e-5)
    normal = vec[:,:,:2] / length[:,:,None] * 0.5 + 0.5
    b = np.empty_like(a)
    b[:,:,:2] = pack(normal,8 if archival else 7)
    roughness = (arm[:,:,1] * parameters.get('Roughness Multiply',1.0)) ** parameters.get('Roughness Power',1.0)
    b[:,:,2] = pack(roughness,8 if archival else 6)
    b[:,:,3] = pack((arm[:,:,2] * parameters.get('Metalness Multiply',1.0)) ** parameters.get('Metalness Power',1.0))
    b_size = write_webp(dest / layer['b'],b)

    c = np.zeros_like(a)
    if layer['hasDisplacement']:
        c[:,:,0] = pack(scalar_map(read_source(name,'Displacement'),size),8 if archival else 7)
    c[:,:,1] = pack(reduce(mask,size))
    if foliage:
        if 'translucency' in SOURCES[name]:
            translucency = scalar_map(read_source(name,'translucency'),size)
        else:
            art = decode(OVERFLOW / f'T_{name}_art_4k_{size}.png')
            translucency = scalar_map(art,size)
        c[:,:,2] = pack(translucency,8 if archival else 7)
    c[:,:,3] = pack(reduce(alpha,size))
    c_size = write_webp(dest / layer['c'],c)
    return a_size,b_size,c_size


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--size', type=int, choices=[512,1024],default=1024)
    parser.add_argument('--out',type=Path,default=ROOT)
    parser.add_argument('--jobs',type=int,default=3)
    parser.add_argument('--archival',action='store_true',help='No 6/7-bit quantization or color compression')
    parser.add_argument('--index-only',action='store_true')
    args = parser.parse_args()
    cv2.setNumThreads(1)
    index = make_index(args.size,args.archival)
    args.out.mkdir(parents=True,exist_ok=True)
    if not args.index_only:
        def encode(layer):
            return cook_one(layer,args.out,args.size,args.archival)

        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            total = np.zeros(3,np.int64)
            for layer,sizes in zip(index['layers'],pool.map(encode,index['layers'])):
                print(f"{layer['index']:2d} {layer['name']:<28}",sizes,flush=True)
                total += sizes
        noise = decode(OVERFLOW/f'T_variation_noise_{args.size}.png')[:,:,:3]
        fog = decode(OVERFLOW/f'T_fog_mask_01a_{args.size}.png')
        n = write_webp(args.out/'variation_noise.webp',reduce(noise,args.size))
        f = write_webp(args.out/'fog_mask.webp',reduce(fog,args.size))
        print(f"WebP bytes {total.tolist()} with {n+f} auxiliary, total {sum(total)+n+f:,}")
    (args.out / 'index.json').write_text(json.dumps(index,indent=2)+'\n')


if __name__ == '__main__':
    main()
