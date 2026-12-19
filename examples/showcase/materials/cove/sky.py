"""Find the solar center in the original Radiance HDR equirectangular image."""
from pathlib import Path
import json
import cv2
import numpy as np
from discover import ROOT
import argparse
from hashlib import sha256
import lighting
from fetch_asset import fetch


SKIES = {
    'clouds': ('kloofendal_48d_partly_cloudy_puresky', 20674857,
               '816340c969d2e60d659051d13ac3c4dc', 'Greg Zaal, sky edits by Jarod Guest'),
    'beach': ('secluded_beach', 25375378,
              'c21da4cb34887774d61aa72741bf4009', 'Greg Zaal'),
}


def analyze(key, dest):
    name, size, digest, authors = SKIES[key]
    source = {'size':size, 'md5':digest,
              'url':f'https://dl.polyhaven.org/file/ph-assets/HDRIs/hdr/4k/{name}_4k.hdr'}
    path = dest / Path(source['url']).name
    fetch(source, path)
    pixels = cv2.imread(str(path), cv2.IMREAD_UNCHANGED)[:, :, ::-1]
    h, w, _ = pixels.shape
    luminance = pixels @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    count = round(h * w * 0.00001)
    bright = np.argpartition(luminance.ravel(), -count)[-count:]
    ys, xs = np.unravel_index(bright, (h, w))
    flux = luminance[ys, xs] * np.sin((ys + 0.5) * np.pi / h)
    u = np.angle(np.average(np.exp(2j * np.pi * (xs + 0.5) / w), weights=flux)) / (2 * np.pi) % 1
    v = np.average((ys + 0.5) / h, weights=flux)
    y, x = np.unravel_index(luminance.argmax(), (h, w))
    sun_x, sun_y = u * w, v * h
    l, e = (u - 0.5) * 2 * np.pi, (0.5 - v) * np.pi
    day = [np.cos(e)*np.cos(l), np.sin(e), np.cos(e)*np.sin(l)]
    scales = np.sin((np.arange(h)+0.5)*np.pi/h)
    mean = np.average(pixels.mean(axis=1), weights=scales, axis=0)
    upper = np.average(pixels[:h//2].mean(axis=1), weights=scales[:h//2], axis=0)
    result = {
        'file': path.name, 'source': source, 'size': [w,h], 'origin': 'top-left',
        'peak': {'pixelIndex': [int(x),int(y)], 'uv': [(x+0.5)/w, (y+0.5)/h],
                 'rgb': pixels[y,x].tolist(), 'luminance':float(luminance[y,x])},
        'sun': {'brightestCount':count,'pixelCenter':[sun_x,sun_y],
                'uv':[u,v], 'longitudeDegrees':float(np.degrees(l)), 'elevationDegrees':float(np.degrees(e)),
                'directionYUp':day, 'u0_5Axis':'+X', 'u0_75Axis':'+Z',
                'bounds':[int(xs.min()),int(ys.min()),int(xs.max()),int(ys.max())]},
        'meanRGB':mean.tolist(), 'upperHemisphereRGB':upper.tolist(),
        'sha256': sha256(path.read_bytes()).hexdigest(),
        'provenance': {'page': f'https://polyhaven.com/a/{name}', 'authors':authors,
                       'license':'CC0 1.0', 'licenseURL':'https://polyhaven.com/license',
                       'use':'Replacement environment for a SkyAtmosphere and VolumetricCloud level'},
        'ueDirectionalLight': {'toSunZUp':[-0.06396961769156151,0.8499974189609836,0.5228883970524321],
                               'intensity':10.0, 'color':[1,1,1]}
    }
    text = json.dumps(result, indent=2) + '\n'
    (dest / 'sky.json').write_text(text)
    print(path, 'Sun elevation', result['sun']['elevationDegrees'], 'peak', result['peak']['luminance'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT)
    parser.add_argument('--sky',choices=SKIES,default='clouds')
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True,parents=True)
    analyze(args.sky, args.out)
    lighting.analyze(args.out)
