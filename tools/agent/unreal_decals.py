"""Convert simple Unreal decal materials to Schwartz's existing projected texture records."""

import math

import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

from .asset_maps import _byte, _linear, _srgb
from .project import inside, name, number, vector


def matrix(row):
    """UE local X is depth. Project local Z then -Y from Y-up world metres."""
    size = vector(row["size"], 1e-5, 1e8, "decal size")
    metres = .01 * np.multiply(size, vector(row["s"], -1e6, 1e6, "decal scale"))
    q = row["q"]
    if min(abs(metres)) < 1e-5 or len(q) != 4 or not np.isfinite(q).all():
        raise ValueError("Invalid decal scale or orientation")
    local = Rotation.from_quat(q).as_matrix().T[:, [0, 2, 1]] / metres[:, None]
    local = np.stack((local[0], local[2], -local[1]))
    world = .01 * np.asarray(vector(row["p"], -1e8, 1e8))[[0, 2, 1]]
    return np.column_stack((local, -local @ world)).ravel().tolist()


def _channel(value):
    ch = value.get("channel", "RGB").upper()
    if ch not in ("R", "G", "B", "A", "RGB", "RGBA", ""):
        raise ValueError(f"Unsupported decal channel {ch}")
    return ch or "RGB"


def _uri(value):
    ref = value.get("image")
    return ref["uri"] if ref else None


def _filtered(plane, size):
    im = Image.fromarray(plane)
    return np.asarray(im.resize((size, size), Image.Resampling.BOX))


def paint(path, size, channel, opacity, amount, srgb):
    """Filter premultiplied linear light, with linear alpha even on sRGB images."""
    with Image.open(path, formats=["PNG", "TGA", "WEBP"]) as source:
        if max(source.size) > 8192 or source.width * source.height > 16 * 1024**2:
            raise ValueError("Reduce decal input to at most 16 megapixels")
        raw = np.asarray(source.convert("RGBA"))
    lut = _linear(np.arange(256, dtype=np.uint8)) if srgb else np.arange(256, dtype="f4") / 255
    alpha = np.full(raw.shape[:2], amount, "f4")
    if opacity == "A":
        alpha *= raw[..., 3].astype("f4") / 255
    elif opacity:
        alpha *= lut[raw[..., "RGB".index(opacity[0])]]
    data = np.empty((size, size, 4), dtype=np.uint8)
    data[..., 3] = _byte(_filtered(alpha, size))
    for j in range(3):
        value = raw[..., "RGBA".index(channel[j] if len(channel) >= 3 else channel)]
        c = value.astype("f4") / 255 if channel == "A" else lut[value]
        data[..., j] = _srgb(_filtered(alpha * c, size))
    return Image.fromarray(data)


def _material(params, sources, side, folder, dst, layers):
    base = params.get("BASE_COLOR", {})
    uri = _uri(base)
    if not uri:
        raise ValueError("Expected a mapped decal base")
    opacity = params.get("OPACITY", {})
    roughness = params.get("ROUGHNESS", {})
    light = params.get("EMISSIVE_COLOR", {})
    if any(_uri(x) not in (None, uri) for x in (opacity, roughness, light)):
        raise ValueError("Separate projector textures need a material bake")
    if light and _uri(light) != uri:
        raise ValueError("Constant projector emission needs a material bake")
    tint = vector(base["factor"], 0, 4096, "decal tint")
    rough = number(roughness.get("factor", [.5])[0], 0, 1, "decal roughness")
    if _uri(roughness):
        if _channel(roughness) != "R" or rough != 1:
            raise ValueError("Expected unscaled projector roughness in red")
        rough = -1
    emission = vector(light.get("factor", [0] * 3), 0, 4096, "decal emission")
    channel = _channel(base)
    mask = _channel(opacity) if _uri(opacity) else ""
    amount = number(opacity.get("factor", [1])[0], 0, 1, "decal opacity")
    srgb = sources.get(uri, {}).get("srgb", True)
    key = (uri, channel, mask, amount, srgb)
    if key not in layers:
        i = len(layers)
        if i >= 256 or (i + 1) * side * side > 32 * 1024**2:
            raise ValueError("Decal image budget exceeded, reduce texture size")
        path = inside(folder, uri)
        target = inside(dst, f"d{i}.webp")
        paint(path, side, channel, mask, amount, srgb).save(target, lossless=True, exact=True)
        layers[key] = i
    return [*tint, layers[key], *emission, rough, 4, 1, 0, 0]


def convert_projectors(data, source, root, size, issues, skipped):
    """Keep decal labels and order without creating fake mesh instances."""
    candidates = [a for a in data["actors"] if a["cls"] == "DecalActor" and a.get("visible", True)]
    if not candidates:
        return None
    if len(candidates) > 4096:
        raise ValueError("Split levels with more than 4096 projectors")
    folder = inside(source.parent, "glb")
    dst = inside(root, "decals")
    dst.mkdir()
    entries, materials, layers = [], {}, {}
    sources = data.get("textureSources", {})
    for row in sorted(candidates, key=lambda a: a.get("order", 0)):
        material = row.get("material")
        try:
            projection = matrix(row)
            if material not in materials:
                props = data.get("decalMaterials", {}).get(material)
                if not props:
                    raise ValueError("Missing projector material")
                materials[material] = _material(props, sources, size, folder, dst, layers)
            entries.append(dict(source=row["name"], label=row.get("label") or row["name"],
                                order=row.get("order", 0), material=material,
                                record=projection + materials[material]))
        except (ValueError, KeyError, OSError) as exc:
            issues.append(f"{row['name']} skipped projector {material}: {exc}")
            skipped["Unsupported projector"] += 1
    return dict(images=[f"d{i}.webp" for i in range(len(layers))], entries=entries) if entries else None


def assemble_projectors(root, decals, actors, pack, dest):
    """Cull by each recipient's bounds. The shader clips the exact oriented box."""
    entries, images = decals["entries"], decals["images"]
    if not 1 <= len(entries) <= 4096 or not 1 <= len(images) <= 256:
        raise ValueError("Invalid decal array size")
    side = 0
    for i, file in enumerate(images):
        path = inside(root, "decals", name(file))
        with Image.open(path, formats=["WEBP"]) as im:
            side = side or im.width
            if (im.size != (side, side) or side > 4096 or side * side * len(images) > 32 * 1024**2):
                raise ValueError("Invalid decal dimensions")
        label = f"decal-{i}.webp"
        (dest / label).write_bytes(path.read_bytes())
        pack["images"].append(label)
    for entry in sorted(entries, key=lambda x: x["order"]):
        line = entry["record"]
        if (len(line) != 24 or not all(type(v) in (float, int) and math.isfinite(v) for v in line)
                or type(line[15]) is not int or not 0 <= line[15] < len(images)):
            raise ValueError("Invalid decal record")
        pack["decals"].append(line)
    box = np.array([d[:12] for d in pack["decals"]]).reshape(-1, 3, 4)
    for actor in actors:
        if not actor["triangles"]:
            continue
        lo, hi = np.asarray(actor["bounds"])
        relative = box[:, :, :3] @ ((lo + hi) / 2) + box[:, :, 3]
        reach = abs(box[:, :, :3]) @ ((hi - lo) / 2)
        refs = np.flatnonzero(np.all(abs(relative) <= 1.0001 + reach, axis=1)).tolist()
        if len(refs) > 64:
            raise ValueError(f"More than 64 decal candidates on {actor['name']}")
        if refs:
            for i in range(actor["first"], actor["first"] + actor["count"]):
                pack["instances"].append(dict(id=i + 1, refs=refs))
