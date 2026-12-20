"""Material conversion to the three texture arrays consumed by shaders/surfaces.glsl."""

from io import BytesIO
from contextlib import contextmanager
from contextvars import ContextVar
import hashlib
import json
from pathlib import Path

import numpy as np
from PIL import Image, UnidentifiedImageError
from scipy.ndimage import gaussian_filter


def check_size(size):
    if type(size) is not int or not 1 <= size <= 4096:
        raise ValueError("Choose a texture size from 1 to 4096")


_cache = ContextVar("schwartz_texture_cache", default=None)


@contextmanager
def shared_images():
    """Unreal modules often share the same 4K texture. Decode once per conversion."""
    token = _cache.set({})
    try:
        yield
    finally:
        _cache.reset(token)


def read_pixels(file, side):
    cache = _cache.get()
    if cache is None or isinstance(file, Path) or side > 1024:
        return _decode(file, side)
    key = (hashlib.sha256(file).digest(), side)
    if key not in cache:
        pixels = _decode(file, side)
        if sum(item.nbytes for item in cache.values()) + pixels.nbytes > 64 << 20:
            cache.pop(next(iter(cache)))
        cache[key] = pixels
    # Channel packing mutates its input arrays.
    return cache[key].copy()


def _decode(file, side):
    # Packed data maps use alpha as an independent scalar. Resize each channel
    # separately to avoid premultiplying normals by their metallic value.
    try:
        with Image.open(
            file if isinstance(file, Path) else BytesIO(file),
            formats=["JPEG", "PNG", "WEBP", "BMP", "TGA", "TIFF", "PPM"],
        ) as src:
            if src.width * src.height > 64 * 1024**2:
                raise ValueError("Reduce images to at most 64 megapixels before import")
            # Stay bounded for 4K source maps. Pillow's split() materialises all
            # four full-size planes and convert("RGBA") copies an RGBA image.
            pixels = src if src.mode == "RGBA" else src.convert("RGBA")
            return np.stack([
                np.asarray(pixels.getchannel(c).resize((side, side), Image.Resampling.LANCZOS))
                for c in "RGBA"
            ], axis=-1)
    except UnidentifiedImageError as exc:
        raise ValueError(
            f"Unsupported texture {file if isinstance(file, Path) else 'in glTF'}"
        ) from exc


def _byte(x):
    return np.rint(np.clip(x, 0.0, 1.0) * 255).astype(np.uint8)


def _srgb(x):
    return _byte(
        np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.maximum(x, 0.0) ** (1 / 2.4) - 0.055)
    )


def _linear(x):
    x = x.astype(np.float32) / 255.0
    return np.where(x < 0.04045, x / 12.92, ((x + 0.055) / 1.055) ** 2.4)


def write_layer(dest, index, a, b, c):
    files = {}
    for key, pixels in zip("abc", (a, b, c)):
        files[key] = f"{key}{index}.webp"
        Image.fromarray(pixels).save(dest / files[key], lossless=True, exact=True, method=4)
    return files


def _flat(side, *rgba):
    return np.broadcast_to(np.array(rgba, dtype=np.uint8), (side, side, 4)).copy()


def _detail(height, strength):
    # The height and normal maps repeat. Central differences on opposite
    # borders make the slope continuous at the UV wrap.
    def slope(axis):
        return 0.5 * (np.roll(height, -1, axis) - np.roll(height, 1, axis))

    n = np.stack([-strength * slope(1), -strength * slope(0), np.ones_like(height)], axis=-1)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    return _byte(0.5 + 0.5 * n)


def _product(m, side):
    """Decode a graph multiplier before filtering. Keep RGB modulation if it is not grey."""
    channel = m["mask_channel"].upper()
    if channel not in ("RGB", "RGBA", "R", "G", "B", "A"):
        raise ValueError("Unsupported base multiplier channel")
    lut = list(range(256))
    if m["mask_srgb"] and channel != "A":
        lut = _byte(_linear(np.arange(256, dtype=np.uint8))).tolist()
    with Image.open(BytesIO(m["paint"]), formats=["PNG", "WEBP", "JPEG"]) as source:
        if source.width * source.height > 64 * 1024**2:
            raise ValueError("Reduce paint masks to 64 megapixels")
        raw = source.convert("RGBA")
        planes = [np.asarray(raw.getchannel(c).point(lut).resize((side, side), Image.Resampling.BOX))
                  for c in channel[:3]]
    if len(planes) == 1 or all(np.array_equal(planes[0], x) for x in planes[1:]):
        return planes[0]
    return np.stack(planes, axis=-1)


def pack_material(m, dest, side, layers, warnings):
    color = m.get("albedo", [1.0, 1.0, 1.0])
    opacity = m.get("opacity_factor", color[3] if len(color) == 4 else 1.0)
    metal, rough = m.get("metallic", 0.0), m.get("roughness", 0.6)
    emission = np.asarray(m.get("emission", [0.0, 0.0, 0.0]), float)
    cutoff = m.get("cutoff", 0.5)
    alpha = m.get("alpha", "OPAQUE")
    if alpha == "BLEND":
        warnings.append("BLEND transparency uses an alpha cutout approximation.")
        # Keep a uniformly translucent pane visible, even below 50% opacity.
        cutoff = min(0.5, max(0.5 / 255.0, opacity * 0.5))
    if (
        len(color) not in (3, 4)
        or emission.shape != (3,)
        or not np.isfinite(emission).all()
        or np.min(emission) < 0
        or not all(0 <= f <= 1 for f in (metal, rough, cutoff, opacity))
        or not all(0 <= x <= 4096 for x in color[:3])
    ):
        raise ValueError(f"Invalid surface factors for {m['name']}")
    flags = (64 if m.get("two_sided") else 0) | (1 if alpha in ("MASK", "BLEND") else 0)
    if m.get("sine"):
        flags |= 8
    layer, gain = -1, 0.0
    if (
        flags & 1
        or emission.max()
        or any(
            key in m
            for key in ("base", "normal", "bump", "ao", "orm", "rough", "metal", "light", "opacity", "paint")
        )
    ):
        layer = len(layers)
        if layer >= 256:
            raise ValueError("Split the asset into sets of at most 256 texture layers")
        a = read_pixels(m["base"], side) if "base" in m else _flat(side, 255, 255, 255, 255)
        b = _flat(side, 128, 128, 255, 255)
        c = _flat(side, 0, 0, 0, 255)
        if flags & 1:
            coverage = a[..., 3].astype(np.float32) / 255.0
            if "opacity" in m:
                coverage *= read_pixels(m["opacity"], side)[..., 0] / 255.0
            c[..., 3] = _byte(opacity * coverage)
        if "paint" in m:
            product = _product(m, side)
            if product.ndim == 2 and not flags & 1:
                c[..., 3] = product
                flags |= 2
            else:
                # Coverage already owns C.a, or colour modulation needs three channels.
                if product.ndim == 2:
                    product = product[..., None]
                a[..., :3] = _srgb(_linear(a[..., :3]) * (product / 255.0))
        a[..., 3] = 255
        if "ao" in m:
            occlusion = read_pixels(m["ao"], side)[..., 0] / 255.0
            a[..., 3] = _byte(1.0 - m.get("ao_strength", 1.0) * (1.0 - occlusion))
        if "normal" in m:
            b[..., :2] = read_pixels(m["normal"], side)[..., :2]
        elif "bump" in m:
            h = read_pixels(m["bump"], side)[..., 0].astype(np.float32) / 255.0
            b[..., :2] = _detail(h, 1.0)[..., :2]
        if "orm" in m:
            b[..., 2:] = read_pixels(m["orm"], side)[..., 1:3]
        for channel, field in ((2, "rough"), (3, "metal")):
            if field in m:
                b[..., channel] = read_pixels(m[field], side)[..., 0]
        if emission.max() > 0.0:
            gain = float(emission.max() * m.get("gain", 1.0))
            radiance = emission / emission.max()
            if "light" in m:
                radiance = radiance * _linear(read_pixels(m["light"], side)[..., :3])
            c[..., :3] = _srgb(radiance)
        layers.append(write_layer(dest, layer, a, b, c))

    row = [
        *color[:3],
        layer,
        m.get("normal_scale", 1.0),
        rough,
        metal,
        gain,
        flags,
        cutoff,
        1.0,
        1.0,
    ]
    if not np.isfinite(row).all() or gain < 0.0 or gain > 4096:
        raise ValueError("Unsupported material parameter")
    return row


def generate_material(
    source: Path, dest: Path, *, size=512, roughness=0.55, metallic=0.0, strength=1.0
):
    """Estimate detail from a tileable albedo/height image and emit an editable PBR set."""
    check_size(size)
    if not 0 <= roughness <= 1 or not 0 <= metallic <= 1 or not 0 <= strength <= 128:
        raise ValueError("Roughness and metallic must be in [0,1] and strength in [0,128]")
    a = read_pixels(source, size)
    height = _linear(a[..., :3]) @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    normal = _detail(height, strength)
    micro = gaussian_filter(height, 0.8, mode="wrap")
    broad = gaussian_filter(height, min(12.0, max(1.0, size / 60.0)), mode="wrap")
    cavity = np.maximum(0.0, broad - height) * strength
    a[..., 3] = _byte(1.0 - cavity)
    b = _flat(size, 0, 0, 0, _byte(metallic))
    b[..., :2] = normal[..., :2]
    b[..., 2] = _byte(roughness + 0.35 * (micro - height) * strength)
    c = _flat(size, 0, 0, 0, 255)
    layer = write_layer(dest, 0, a, b, c)
    orm = np.dstack((a[..., 3], b[..., 2:]))
    Image.fromarray(normal).save(dest / "normal.png")
    Image.fromarray(orm).save(dest / "orm.png")
    info = dict(
        version=1,
        source=source.name,
        material_names=[source.stem],
        texture_size=size,
        materials=[[1.0, 1.0, 1.0, 0, 1.0, 1.0, 1.0, 0.0, 0, 0.0, 1.0, 1.0]],
        layers=[layer],
        maps={"normal": "normal.png", "occlusion_roughness_metallic": "orm.png"},
        parameters=dict(strength=strength, roughness=roughness, metallic=metallic),
        warnings=["Detail is estimated from image luminance. Metallic uses the supplied scalar."],
    )
    (dest / "material.json").write_text(json.dumps(info, indent=2, allow_nan=False) + "\n")
    return info
