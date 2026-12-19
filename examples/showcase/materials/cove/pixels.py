"""Common linear-light resampling, cutout filtering and packed texture writing."""
from pathlib import Path
import io
import cv2
import numpy as np
from PIL import Image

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
