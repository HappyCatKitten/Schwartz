#!/usr/bin/env python3
"""Bake original level geometry into a relightable atlas via an offline Embree helper."""
import argparse
import functools
import json
import math
from pathlib import Path
import struct
import subprocess
import time

import numpy as np
from PIL import Image


@functools.lru_cache(maxsize=256)
def read_glb(path):
    """Read the static, single-primitive GLBs emitted by the level extractor."""
    data = path.read_bytes()
    magic, version, length, size, kind = struct.unpack_from("<4sIII4s", data)
    if (magic, version, length, kind) != (b"glTF", 2, len(data), b"JSON"):
        raise ValueError(f"{path}: expected glTF 2.0 binary")
    meta = json.loads(data[20:20+size])
    binary = memoryview(data)[28+size:]
    mesh, = meta["meshes"]
    primitive, = mesh["primitives"]

    def read(i):
        a = meta["accessors"][i]
        view = meta["bufferViews"][a["bufferView"]]
        dtype = np.dtype({5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        components = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        stride = view.get("byteStride", dtype.itemsize * components)
        offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.ndarray((a["count"], components), dtype, buffer=binary, offset=offset,
                          strides=(stride, dtype.itemsize))

    attr = primitive["attributes"]
    return (read(attr["POSITION"]), read(attr["NORMAL"]), read(attr["TEXCOORD_0"]),
            read(attr["TEXCOORD_1"]), read(primitive["indices"]).reshape(-1, 3).astype(np.int32))


def cross2(a, b):
    return a[..., 0] * b[..., 1] - a[..., 1] * b[..., 0]


def triangle_area(points):
    d1 = points[:, 1] - points[:, 0]
    d2 = points[:, 2] - points[:, 0]
    if points.shape[-1] == 2:
        return np.abs(cross2(d1, d2)) * .5
    return np.linalg.norm(np.cross(d1, d2), axis=-1) * .5

def unit(v):
    lengths = np.linalg.norm(v, axis=-1, keepdims=True)
    if np.any(~np.isfinite(lengths)) or np.any(lengths < 1e-12):
        raise ValueError("Invalid direction or normal")
    return v / lengths


def world(v):
    """Convert cm in Unreal's Z-up system to metres in the GLB basis."""
    return np.asarray(v)[..., [0, 2, 1]] * .01


def components(actor):
    x, y, z, w = unit(np.asarray(actor["q"]))
    rotation = np.array([
        [1 - 2*(y*y + z*z), 2*(x*y - z*w), 2*(x*z + y*w)],
        [2*(x*y + z*w), 1 - 2*(x*x + z*z), 2*(y*z - x*w)],
        [2*(x*z - y*w), 2*(y*z + x*w), 1 - 2*(x*x + y*y)]
    ])
    if not np.allclose(rotation[:, 0], actor["forward"], atol=1e-5):
        raise ValueError(f"{actor['name']}: unexpected quaternion convention")
    return (world(actor["p"]), rotation[[0, 2, 1]][:, [0, 2, 1]],
            np.asarray(actor["s"])[[0, 2, 1]])


def box(floor):
    """Construct the generic 1 m cube and the 10 m ground slab mathematically.

    The slab uses its top as the UV1 receiver. The other five faces occlude
    but do not use the top face's lightmap.
    """
    corners = np.array([[x, y, z] for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)])
    faces = np.array([[2, 3, 7, 6], [0, 4, 5, 1], [0, 1, 3, 2],
                      [4, 6, 7, 5], [0, 2, 6, 4], [1, 5, 7, 3]])
    points = corners[faces].astype(float)
    if floor:
        points = points * [5., .25, 5.] + [0., -.25, 0.]
    else:
        points *= .5
    normals = unit(np.cross(points[:, 1] - points[:, 0], points[:, 2] - points[:, 0]))
    indices = (np.array([[0, 1, 2], [2, 3, 0]])[None] +
               np.arange(6)[:, None, None] * 4).reshape(-1, 3)
    uv = np.zeros((24, 2))
    if floor:
        uv[:4] = points[0][:, [0, 2]] / 10 + .5
    return points.reshape(-1, 3), normals.repeat(4, axis=0), uv * 16, uv, indices


def geometry(source, scene):
    """Preserve distinct transforms and light coordinates for each mesh instance."""
    for actor in scene["actors"]:
        if (actor["cls"] != "StaticMeshActor" or not actor["visible"]
                or not actor["mesh"] or actor["mesh"] == "/Engine/EngineSky/SM_SkySphere"):
            continue
        model = scene["meshes"][actor["mesh"]]["name"]
        floor = actor["mesh"] == "/Engine/MapTemplates/SM_Template_Map_Floor"
        cube = actor["mesh"] == "/Engine/BasicShapes/Cube"
        if floor or cube:
            vertices, normals, uv, charts, faces = box(floor)
        else:
            vertices, normals, uv, charts, faces = read_glb(source / "glb" / (model + ".glb"))
        t, r, s = components(actor)
        pos = (vertices * s) @ r.T + t
        normal = unit((normals / s) @ r.T)
        if np.prod(s) < 0:
            faces = faces[:, [1, 0, 2]]
        tris = np.concatenate((pos, normal, uv, charts), axis=1)[faces].astype("<f4")
        if not np.isfinite(tris).all():
            raise ValueError(f"{actor['name']}: non-finite vertex data")
        center, extent = world(actor["bounds"])
        if np.max(np.abs(pos - center) - extent) > .02:
            raise ValueError(f"{actor['name']}: geometry outside level bounds")
        if not cube:
            if charts.min() < -.0001 or charts.max() > 1.0001:
                raise ValueError(f"{actor['name']}: expected lightmap UVs in [0,1]")
            occupied = triangle_area(tris[..., 8:]).sum()
            if occupied <= 0 or occupied > 1.01:
                raise ValueError(f"{actor['name']}: unexpected lightmap chart area {occupied}")
        else:
            occupied = 0.
        area = triangle_area(tris[:2 if floor else None, :, :3]).sum()
        yield dict(actor=actor, model=model, tris=tris, floor=floor,
                   center=center, extent=extent, area=float(area), occupied=float(occupied))


def priorities(items, scene):
    """Allocate detail to the two cameras and objects near the street."""
    cameras = [a for a in scene["actors"] if a["cls"] == "CineCameraActor"]
    eye = np.array([world(a["p"]) for a in cameras])
    direction = np.array([unit(world(a["forward"])) for a in cameras])
    for item in items:
        if not item["occupied"]:
            continue
        c, ext = item["center"], item["extent"]
        v = c - eye
        distance = np.linalg.norm(np.maximum(np.abs(v) - ext, 0.), axis=1)
        behind = (v * direction).sum(axis=1) < -np.linalg.norm(ext)
        near = np.min(distance + np.where(behind, 15., 0.))
        # Keep close-ups detailed between cameras too. The street runs along Z.
        street = np.linalg.norm(np.maximum(np.abs(c - [-5., 2., 4.]) -
                                           ext - [6., 1., 28.], 0.))
        weight = np.clip(max(13. / (near + 5), .79 * 10 / (street + 8)), .16, 1.7)
        item["weight"] = weight * math.sqrt(item["area"] / item["occupied"])
        item["minimum"] = (64 if len(item["tris"]) >= 900 else
                            44 if len(item["tris"]) >= 128 else 32)
        item["maximum"] = 128 if near > 60 else 384


def pack(items, size):
    """Skyline packing on a four-pixel grid. Reserve two texels on each side."""
    def layout(density):
        needs = []
        for i, item in enumerate(items):
            if item["occupied"] == 0:
                continue
            n = min(max(density * item["weight"], item["minimum"]), item["maximum"])
            width = size // 8 if item["floor"] else max(3, math.ceil((n * size/4096 + 4) / 4))
            needs.append((width, i))
        if sum(w*w for w, _ in needs) > (size//4)**2:
            return None
        skyline = np.zeros(size // 4, np.int32)
        rects = {}
        for width, i in sorted(needs, reverse=True):
            heights = np.lib.stride_tricks.sliding_window_view(skyline, width).max(axis=1)
            x = int(heights.argmin())
            y = int(heights[x])
            if y + width > len(skyline):
                return None
            skyline[x:x+width] = y + width
            rects[i] = (x*4, y*4, width*4)
        return rects

    lo, hi = 0., 128.
    best = layout(0.)
    for _ in range(14):
        mid = .5 * (lo + hi)
        rects = layout(mid)
        if rects is None:
            hi = mid
        else:
            lo, best = mid, rects
    if not best:
        raise ValueError("Scene does not fit minimum chart sizes at this resolution")
    result = {}
    for i, item in enumerate(items):
        x, y, w = item["rect"] = best.get(i, (0, 0, 0))
        if w:
            name = item["actor"]["name"]
            result[name] = [(x+2) / size, (y+2) / size, (w-4) / size, (w-4) / size]
    return result

def opaque_geometry(items):
    """Keep the original chart layout and pass light through the window panes."""
    solid = []
    for item in items:
        material, = item["actor"]["materials"]
        if material.rsplit("/", 1)[-1] != "Glass":
            solid.append(item)
        elif item["rect"][2]:
            raise ValueError("Expected glass panes without lightmap charts")
    return solid


def reflectances(items, materials, resolution=128, rgb=False):
    """Make a low-pass linear diffuse map per unique material for bounce rays."""
    index = json.loads((materials / "index.json").read_text())
    layers = {layer["index"]: layer for layer in index["layers"]}
    weights = np.array([.2126, .7152, .0722], dtype=np.float32)
    lookup = np.arange(256, dtype=np.float32) / 255.
    lookup = np.where(lookup <= .04045, lookup / 12.92, ((lookup+.055) / 1.055)**2.4)

    @functools.lru_cache(maxsize=2)
    def diffuse(number):
        layer = layers[number]
        base = np.asarray(Image.open(materials / layer["a"]).convert("RGB"))
        metal = np.asarray(Image.open(materials / layer["b"]).convert("RGBA"))[..., 3]
        a = lookup[base] * (1 - metal[..., None].astype(np.float32)/255.)
        if layer["hasMask"]:
            mask = Image.open(materials / layer["c"]).convert("RGBA").getchannel("A")
            mask = mask.resize((a.shape[1], a.shape[0]), Image.Resampling.BILINEAR)
            a *= np.asarray(mask, np.float32)[..., None]/255.
        return a

    maps, indices = [], {}
    for item in items:
        material, = item["actor"]["materials"]
        name = material.rsplit("/", 1)[-1]
        if name not in indices:
            if name in index["special"]:
                single = index["special"][name]
                color = np.asarray(single["color"], np.float32) * (1 - single.get("metallic", 0))
                small = (np.broadcast_to(color, (resolution, resolution, 3)) if rgb else
                         np.full((resolution, resolution), np.dot(color, weights), np.float32))
            else:
                instance = index["instances"].get(name, {})
                paint = np.asarray(instance.get("paintColor", [1., 1., 1.]), np.float32)
                number = instance["layer"] if instance else index["materials"][name]
                def shrink(channel):
                    return np.asarray(Image.fromarray(channel).resize(
                        (resolution, resolution), Image.Resampling.BOX))
                if rgb:
                    small = np.stack([shrink(ch) for ch in diffuse(number).transpose(2, 0, 1)], axis=2)
                    small *= paint
                else:
                    small = shrink(diffuse(number) @ (weights * paint))
            indices[name] = len(maps)
            maps.append(np.clip(small, 0, 1))
        item["material"] = indices[name]
    return np.stack(maps).astype("<f4")


def scene_buffer(items, maps, size, sun, radius, samples, sun_samples, threads):
    """Pack transient world triangles and downsampled reflectance for either tracer."""
    count = sum(len(item["tris"]) for item in items)
    data = bytearray(struct.pack("<4s8I4f", b"SLM1", size, count, len(items), len(maps),
                                 maps.shape[1], samples, sun_samples, threads, *sun, radius))
    for item in items:
        data.extend(struct.pack("<5I", len(item["tris"]), item["material"], *item["rect"]))
    for item in items:
        data.extend(item["tris"].tobytes())
    data.extend(maps.tobytes())
    return data


def integrate(helper, items, maps, size, sun, radius, samples, sun_samples, threads):
    data = scene_buffer(items, maps, size, sun, radius, samples, sun_samples, threads)
    payload = subprocess.run([str(helper.resolve())], input=data, stdout=subprocess.PIPE,
                             check=True).stdout
    populated, total, conflicts = struct.unpack_from("<3I", payload)
    result = np.frombuffer(payload, dtype=np.uint8, offset=12).reshape(size, size, 4)
    return result, dict(chartCenters=populated, coveredTexels=total,
                        uvOverlapConflicts=conflicts,
                        sceneTriangles=sum(len(item['tris']) for item in items))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=Path("../lab"), help="scene.json and glb/")
    parser.add_argument("--materials", type=Path, default=Path("../materials"), help="cooked WebP maps")
    parser.add_argument("--helper", type=Path, default=Path(__file__).with_name("trace-light"))
    parser.add_argument("--output", type=Path, default=Path("."))
    parser.add_argument("--size", type=int, default=4096, help="atlas width and height in texels")
    parser.add_argument("--samples", type=int, default=256, help="cosine hemisphere samples per texel")
    parser.add_argument("--sun-samples", type=int, default=64, help="primary area-light samples per texel")
    parser.add_argument("--threads", type=int, default=8)
    parser.add_argument("--sun", type=float, nargs=3, metavar=("X", "Y", "Z"),
                        help="Override the direction toward the sun in world space (Y up)")
    parser.add_argument("--sun-radius", type=float, default=.45, help="sun disk angular radius, degrees")
    args = parser.parse_args()
    if args.size % 8 or not 1024 <= args.size <= 8192:
        parser.error("--size must be a multiple of 8 in [1024, 8192]")
    if not (1 <= args.samples <= 65536 and 1 <= args.sun_samples <= 65536):
        parser.error("Sample counts must be in [1, 65536]")
    if not (1 <= args.threads <= 256 and 0 <= args.sun_radius <= 45):
        parser.error("Invalid thread count or sun radius")

    start = time.monotonic()
    scene = json.loads((args.source / "scene.json").read_text())
    light = next(a for a in scene["actors"] if a["cls"] == "DirectionalLight")
    sun = unit(np.asarray(args.sun) if args.sun else -world(light["forward"]))
    items = list(geometry(args.source, scene))
    priorities(items, scene)
    layout = pack(items, args.size)
    solid = opaque_geometry(items)
    print(f"{len(layout)} receivers, {len(items)-len(solid)} glass actors excluded, sun toward {sun}", flush=True)
    maps = reflectances(solid, args.materials)
    print(f"Tracing {args.size}² with {len(maps)} reflectance maps", flush=True)
    result, info = integrate(args.helper, solid, maps, args.size, sun, args.sun_radius,
                             args.samples, args.sun_samples, args.threads)
    info.update(dict(size=args.size, actors=len(items), receivers=len(layout),
                     transparentGlass=len(items)-len(solid),
                     sunToward=sun.tolist(), sunRadiusDegrees=args.sun_radius,
                     hemisphereSamples=args.samples, sunSamples=args.sun_samples,
                     orientation="image top-left, GLB TEXCOORD_1 scaled then biased",
                     encoding={"r": "cosine-weighted sky visibility over the upper hemisphere",
                               "g": "directional visibility toward sun without normal cosine",
                               "b": "square root of 1-bounce diffuse directional irradiance ratio",
                               "a": "2 m ambient visibility with smooth falloff"}))
    args.output.mkdir(parents=True, exist_ok=True)
    print(f"Encoding {info['coveredTexels']:,} shaded texels", flush=True)
    atlas = args.output / "atlas.webp"
    Image.fromarray(result).save(atlas, lossless=True, quality=100, method=5, exact=True)
    if not np.array_equal(np.asarray(Image.open(atlas).convert("RGBA")), result):
        raise RuntimeError("Lossless WebP failed round-trip")
    for path, obj in (("atlas.json", layout), ("atlas-info.json", info)):
        (args.output / path).write_text(json.dumps(obj, indent=1) + "\n")
    print(f"Wrote {atlas} ({atlas.stat().st_size:,} bytes) in {time.monotonic()-start:.1f}s")


if __name__ == "__main__":
    main()
