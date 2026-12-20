"""Build the optional small UV maps for Schwartz's world-space light field.

The wire format is little endian. Two u32 values (resolution, material count)
precede one record per material in surface index order. Each record starts
with eight f32 values (UV scale XY, emission gain, coverage threshold, linear
base RGB, metallic factor), followed by resolution² contiguous texels in
top-left row order. Each texel contains linear albedo RGB, metallic, linear
emission RGB and coverage in eight unsigned normalized bytes.
"""
from pathlib import Path
import math
import struct

import cv2
import numpy as np
from PIL import Image


_X = np.arange(256, dtype=np.float64) / 255.
_LINEAR = np.where(_X <= .04045, _X / 12.92, ((_X + .055) / 1.055) ** 2.4).astype(np.float32)


def _image(root, name):
    path = (root / name).resolve()
    if not path.is_relative_to(root):
        raise ValueError(f"Outside the project directory: {name}")
    with Image.open(path) as src:
        return np.asarray(src.convert("RGBA"))


def _mean(values, side):
    return cv2.resize(values, (side, side), interpolation=cv2.INTER_AREA)


def _texture(root, layer, side, flags, cutoff, metallic):
    a, b, c = (_image(root, layer[k]) for k in "abc")
    if a.shape != b.shape:
        raise ValueError("Surface color and packed normal layers must have the same size")
    # Decode *before* taking the area mean. Scalar channels are already
    # linear. Normal, roughness and precomputed occlusion do not enter the
    # diffuse field, which computes its own visibility from the geometry.
    base = _LINEAR[a[:, :, :3]]
    metal = b[:, :, 3].astype(np.float32) / 255.
    light = _LINEAR[c[:, :, :3]]
    pixels = np.empty((side, side, 8), dtype=np.float32)
    pixels[:, :, 7] = 1.
    if flags & 2:
        mask = cv2.resize(c[:, :, 3].astype(np.float32) / 255., a.shape[1::-1],
                          interpolation=cv2.INTER_LINEAR)
        base *= mask[:, :, None]

    # Downsample diffuse reflectance before separating its factors again.
    # Otherwise a bright metal fitting and its dark plastic mount would
    # incorrectly reflect a lot of diffuse light.
    weight = 1. - metallic * metal
    if flags & 1:
        # Keep hidden texels from darkening nearby visible ones. Cutout
        # source resolution can differ from the albedo map's resolution.
        keep = (c[:, :, 3].astype(np.float32) / 255. >= cutoff).astype(np.float32)
        pixels[:, :, 7] = _mean(keep, side)
        visible = cv2.resize(keep, a.shape[1::-1], interpolation=cv2.INTER_NEAREST)
        weight *= visible
        metal *= visible
        base *= visible[:, :, None]
        light *= keep[:, :, None]

    area = _mean(weight, side)
    response = _mean(base * weight[:, :, None], side)
    # Fully metallic regions have no diffuse return. Keep their ordinary
    # albedo in case an art preset changes the metallic factor.
    albedo = _mean(base, side)
    pixels[:, :, 3] = _mean(metal, side)
    pixels[:, :, 4:7] = _mean(light, side)
    if flags & 1:
        coverage = np.maximum(_mean(visible, side), 1.e-8)
        albedo /= coverage[:, :, None]
        pixels[:, :, 3] /= coverage
        pixels[:, :, 4:7] /= np.maximum(pixels[:, :, 7:], 1.e-8)
    pixels[:, :, :3] = np.divide(response, area[:, :, None], out=albedo,
                                 where=area[:, :, None] > 1.e-6)
    return pixels


def cook_bounce(source, pack, side=32):
    """Return a packed map for the Rust field, using paths relative to source.

    Load the same map for both full and compact rendering. The light field
    samples it independently of the visible surface texture quality. Emission
    uses a per-record normalization factor in the gain field. When an art
    preset changes emission, multiply this field by the same ratio.
    """
    root = Path(source).resolve()
    materials, layers = pack["materials"], pack["layers"]
    if type(side) is not int or not (1 <= side <= 64) or side & (side - 1):
        raise ValueError("Expected a power-of-two resolution from 1 to 64")
    if not 1 <= len(materials) <= 1024 or 8 + len(materials) * (32 + 8 * side**2) > 8 * 1024**2:
        raise ValueError("Material probes exceed the field's count or byte budget")
    stream = bytearray(struct.pack("<II", side, len(materials)))
    for i, row in enumerate(materials):
        if len(row) != 12 or not all(math.isfinite(x) for x in row):
            raise ValueError(f"Invalid surface record {i}")
        r, g, b, layer, _, _, metallic, gain, flags, cutoff, u, v = row
        if not (int(layer) == layer and -1 <= layer < len(layers)
                and int(flags) == flags and 0 <= flags <= 255
                and 0 <= cutoff <= 1 and 0 <= metallic <= 1
                and max(abs(u), abs(v)) <= 4096
                and all(0 <= x <= 4096 for x in (r, g, b, gain))):
            raise ValueError(f"Invalid surface parameters {i}")
        flags = int(flags)
        if layer < 0:
            # For an untextured surface GLSL uses the material tint for
            # both albedo and light. The Rust sampler tints only albedo.
            pixels = np.ones((side, side, 8), dtype=np.float32)
            pixels[:, :, 4:7] = (r, g, b)
        else:
            pixels = _texture(root, layers[int(layer)], side, flags, cutoff, metallic)
        # Thin light strips can average below a single 8-bit step. Reserve
        # all eight bits for their actual range and move the common scale
        # into the record. A single scale preserves hue across RGB.
        peak = float(pixels[:, :, 4:7].max())
        if peak > 0.:
            if gain * peak > 4096:
                raise ValueError(f"Emission gain exceeds field range for material {i}")
            pixels[:, :, 4:7] /= peak
            gain *= peak
        stream.extend(struct.pack("<8f", u, v, gain, .5 if flags & 1 else 0., r, g, b, metallic))
        stream.extend(np.rint(pixels.clip(0., 1.) * 255.).astype(np.uint8).tobytes())
    return bytes(stream)
