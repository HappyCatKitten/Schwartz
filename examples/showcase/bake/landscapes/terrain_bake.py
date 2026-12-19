#!/usr/bin/env python3
"""Compute terrain visibility and per-placement sky coefficients from the two Poly Haven UE exports."""
import argparse
import collections
import json
import math
from pathlib import Path
import struct
import subprocess
import time

import numpy as np
from PIL import Image


def unit(v):
    lengths = np.linalg.norm(v, axis=-1, keepdims=True)
    if np.any(~np.isfinite(lengths)) or np.any(lengths < 1e-12):
        raise ValueError("Invalid vector")
    return v / lengths


def world(v):
    return np.asarray(v)[..., [0, 2, 1]] * .01


def transforms(trs):
    """Convert all UE world transforms to row-major affine matrices in GLB axes."""
    p = world(trs[:, :3])
    x, y, z, w = unit(trs[:, 3:7]).T
    r = np.array([
        [1 - 2*(y*y + z*z), 2*(x*y - z*w), 2*(x*z + y*w)],
        [2*(x*y + z*w), 1 - 2*(x*x + z*z), 2*(y*z - x*w)],
        [2*(x*z - y*w), 2*(y*z + x*w), 1 - 2*(x*x + y*y)]
    ]).transpose(2, 0, 1)
    r = r[:, [0, 2, 1]][:, :, [0, 2, 1]]
    s = trs[:, [7, 9, 8]][:, None]
    # A single authored cliff has one collapsed axis. Invertible transforms
    # are required by the ray tracer, so retain it as a thin occluder.
    s = np.where(np.abs(s) < 1e-8, .001, s)
    matrix = np.concatenate([r*s, p[..., None]], axis=2)
    return matrix, r/s


def load_glb(path, slots):
    """Read the fixed static GLB layout emitted by the UE commandlet."""
    data = path.read_bytes()
    magic, version, length, size, kind = struct.unpack_from("<4sIII4s", data)
    if (magic, version, length, kind) != (b"glTF", 2, len(data), b"JSON"):
        raise ValueError(f"{path}: expected glTF 2.0 binary")
    meta = json.loads(data[20:20+size])
    binary = memoryview(data)[28+size:]
    mesh, = meta["meshes"]
    if meta["nodes"] != [{"mesh": 0}]:
        raise ValueError(f"{path}: expected baked node transforms")

    def read(i):
        a = meta["accessors"][i]
        view = meta["bufferViews"][a["bufferView"]]
        dtype = np.dtype({5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        components = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        stride = view.get("byteStride", dtype.itemsize * components)
        offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.ndarray((a["count"], components), dtype, buffer=binary, offset=offset,
                          strides=(stride, dtype.itemsize))

    vertices, triangles = [], []
    count = 0
    for part in mesh["primitives"]:
        attributes = part["attributes"]
        raw = [read(attributes[k]) for k in ("POSITION", "NORMAL", "TEXCOORD_0")]
        v = np.concatenate(raw, axis=1).astype("<f4")
        indices = read(part["indices"]).reshape(-1, 3).astype("<u4")
        if indices.max() >= len(v) or not np.isfinite(v).all() or part.get("mode", 4) != 4:
            raise ValueError(f"{path}: malformed primitive")
        faces = np.empty((len(indices), 4), dtype="<u4")
        faces[:, :3] = indices + count
        faces[:, 3] = slots[part.get("material") or 0]
        vertices.append(v)
        triangles.append(faces)
        count += len(v)
    return np.vstack(vertices), np.vstack(triangles)


def load_meshes(source, scene, mapping, detail):
    if scene.get("terrain", {}).get("height") == "terrain/merged.r16":
        models, lookup, choices = [], {}, {}
        for key, record in scene["meshes"].items():
            if not key.startswith("/Game/"):
                continue
            name = record["name"]
            # The level exporter records the section order separately
            # because some UE fallback meshes dropped empty material slots.
            dense = record.get("dense") if detail <= 0 else None
            variant = dense or record
            path = dense["glb"] if dense else "glb/"+name+".glb"
            slots = [mapping[s.rsplit("/", 1)[-1]] for s in variant["primitive_materials"]]
            mesh = load_glb(source / path, slots)
            if len(mesh[1]) != variant["triangles"]:
                raise ValueError(f"{name}: triangle count changed")
            lookup[key] = len(models)
            choices[name] = "dense" if dense else "glb"
            models.append(mesh)
        return models, lookup, choices
    lods = json.loads((source / "lod_report.json").read_text())
    models, lookup, choices = [], {}, {}
    for key, levels in lods.items():
        name = scene["meshes"][key]["name"]
        paths = [k for k, v in levels.items() if k.startswith("lod/") and v["usable"]]
        level = 2 if "/Foliage/" in key else 1
        path = f"lod/{max(0,level+detail)}"
        if path not in paths:
            path = paths[-1]
        slots = [mapping[s.rsplit("/", 1)[-1]] for s in scene["meshes"][key]["materials"]]
        mesh = load_glb(source / path / (name+".glb"), slots)
        if len(mesh[1]) != levels[path]["triangles"]:
            raise ValueError(f"{name}: triangle count changed")
        lookup[key] = len(models)
        choices[name] = path
        models.append(mesh)
    return models, lookup, choices


def placements(source, scene, lookup):
    """Preserve scene static order followed by flat binary placement order."""
    static, ids = [], []
    for actor in scene["actors"]:
        if actor["cls"] != "StaticMeshActor" or not actor["visible"]:
            continue
        key = actor["mesh"]
        if key not in lookup:
            continue
        if not actor["cast_shadow"] or actor["materials"] != scene["meshes"][key]["materials"]:
            raise ValueError(f"{actor['name']}: unexpected shadow or material override")
        static.append([*actor["p"], *actor["q"], *actor["s"]])
        ids.append(lookup[key])
    packed = np.fromfile(source / "instances.bin", dtype="<f4").reshape(-1, 10)
    offset = 0
    for batch in sorted(scene["instances"], key=lambda item: item["byte_offset"]):
        key = batch["mesh"]
        if (batch["byte_offset"] != offset*40 or not batch["visible"] or not batch["cast_shadow"]
                or batch["materials"] != scene["meshes"][key]["materials"]):
            raise ValueError(f"{key}: unexpected batch placement or material")
        offset += batch["count"]
        ids.extend([lookup[key]]*batch["count"])
    if offset != len(packed):
        raise ValueError("Placement buffer length mismatch")
    trs = np.vstack([np.asarray(static), packed])
    if not np.isfinite(trs).all():
        raise ValueError("Non-finite placement")
    xf, normals = transforms(trs)
    result = np.empty(len(trs), dtype=[("model", "<u4"), ("xf", "<f4", (3, 4)),
                                       ("normal", "<f4", (3, 3))])
    result["model"], result["xf"], result["normal"] = ids, xf, normals
    return result, len(static)


def terrain(source):
    root = source / "terrain"
    info = json.loads((root / "terrain.json").read_text())
    if info["resolution"] == [505, 631] and info["scale"] == [25., 25., 25.]:
        stem, step = "edit_0", .25
        names = ("Gravelly_Sand", "Sandy_Gravel", "Rock_Face", "Tiger_Rock")
    elif info["resolution"] == [1017, 1017] and info["scale"] == [100., 100., 100.]:
        stem, step = "merged", 1.
        names = ("coast", "sand", "cliff", "ocean", "grass")
    else:
        raise ValueError("Unexpected landscape scale or extent")
    width, height = info["resolution"]
    raw = np.fromfile(root / (stem+".r16"), dtype="<u2").reshape(height, width)
    heights = 1. + (raw.astype("<f4") - 32768.) * (step/128)
    layers = [np.fromfile(root / f"{stem}_{name}.r8", dtype="u1") for name in names]
    weights = np.stack(layers, axis=1).reshape(height, width, len(names))
    if not np.all((weights.sum(axis=2) >= 252) & (weights.sum(axis=2) <= 258)):
        raise ValueError("Terrain weights outside expected range")
    return heights, weights


def materials(root, index, resolution=256):
    """Linear diffuse luminance for second hits and full-resolution cutout opacity."""
    lookup = np.arange(256, dtype=np.float32) / 255.
    lookup = np.where(lookup <= .04045, lookup/12.92, ((lookup+.055)/1.055)**2.4)
    weights = np.array([.2126, .7152, .0722], dtype=np.float32)
    props, maps, masks = bytearray(), [], []
    for i, layer in enumerate(index["layers"]):
        if i != layer["index"]:
            raise ValueError("Expected source material layer order")
        base = np.asarray(Image.open(root / layer["a"]).convert("RGB"))
        metal = np.asarray(Image.open(root / layer["b"]).convert("RGBA"))[..., 3]
        diffuse = (lookup[base] @ weights) * (1.-metal.astype(np.float32)/255.)
        small = Image.fromarray(diffuse).resize((resolution, resolution), Image.Resampling.BOX)
        maps.append(np.asarray(small))
        mask = 0xffffffff
        if layer["hasCutout"]:
            mask = len(masks)
            masks.append(np.asarray(Image.open(root / layer["c"]).convert("RGBA"))[..., 3])
        props.extend(struct.pack("<ffII", layer["uvScale"][0], layer["alphaCutoff"],
                                 int(layer["twoSided"]), mask))
    return props, np.stack(maps).astype("<f4"), np.stack(masks)

def geometry_header(weights):
    """Defaults match the extracted landscape grids and their material origins."""
    # West and south refer to the first height sample. offsetZ shifts the
    # material origin relative to that sample, in grid intervals.
    if weights.shape[-1] == 5:
        return -508., -508., 1., 0., -4.
    return -63., -94.5, .25, -126., -1e8


def pack_scene(header, models, records, heights, weights, props, maps, masks, tide=None):
    if heights.shape != weights.shape[:2] or weights.shape[2] not in (4, 5):
        raise ValueError("Height and layer weight dimensions differ")
    if maps.shape[1] != maps.shape[2] or masks.shape[1] != masks.shape[2]:
        raise ValueError("Expected square material maps")
    width, rays, solar, threads, probes, sun, radius = header
    height = round(width*(heights.shape[0]-1)/(heights.shape[1]-1))
    data = bytearray(struct.pack(
        "<4s16I10f", b"LND1", width, height, rays, solar, threads,
        heights.shape[1], heights.shape[0], len(maps), maps.shape[1],
        len(masks), masks.shape[1], len(models), len(records), probes,
        weights.shape[2], int(tide is not None), *sun, radius,
        *geometry_header(weights), 0. if tide is None else tide))
    if weights.shape[2] < 5:
        weights = np.pad(weights, ((0, 0), (0, 0), (0, 1)))
    for block in (heights, weights, props, maps, masks):
        data.extend(block if isinstance(block, bytearray) else block.tobytes())
    for vertices, faces in models:
        data.extend(struct.pack("<2I", len(vertices), len(faces)))
        data.extend(vertices.tobytes())
        data.extend(faces.tobytes())
    data.extend(records.tobytes())
    return data


def trace(helper, blob, width, count):
    payload = subprocess.run([str(helper.resolve())], input=blob,
                             stdout=subprocess.PIPE, check=True).stdout
    height, = struct.unpack_from("<I", blob, 8)
    if len(payload) != count*8 + width*height*4:
        raise RuntimeError("Unexpected output size from terrain tracer")
    sky = np.frombuffer(payload, dtype="<f4", count=count)
    solar = np.frombuffer(payload, dtype="<f4", count=count, offset=count*4)
    if not all(((x >= 0.) & (x <= 1.)).all() for x in (sky, solar)):
        raise ValueError("Invalid placement visibility")
    atlas = np.frombuffer(payload, dtype=np.uint8, offset=count*8).reshape(height, width, 4)
    return atlas, sky, solar


def save_image(out, image):
    temp = out.with_suffix(".tmp.webp")
    Image.fromarray(image).save(temp, lossless=True, quality=100, method=5, exact=True)
    if not np.array_equal(np.asarray(Image.open(temp).convert("RGBA")), image):
        raise RuntimeError("Lossless WebP failed round-trip")
    temp.replace(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=Path("../lab"))
    parser.add_argument("--materials", type=Path, default=Path("../materials"))
    parser.add_argument("--output", type=Path, default=Path("."))
    parser.add_argument("--helper", type=Path, default=Path(__file__).with_name("trace-terrain"))
    parser.add_argument("--width", type=int, help="Atlas width, height follows the ground aspect")
    parser.add_argument("--samples", type=int, default=256, help="Sky, AO and diffuse bounce samples")
    parser.add_argument("--sun-samples", type=int, default=128)
    parser.add_argument("--probe-rays", type=int, default=64, help="Sky rays per placement point")
    parser.add_argument("--threads", type=int, default=5)
    parser.add_argument("--sun", type=float, nargs=3, metavar=("X", "Y", "Z"),
                        help="Override direction toward the sun in world space with Y up")
    parser.add_argument("--sun-radius", type=float, default=.27, help="Solar angular radius in degrees")
    parser.add_argument("--detail", type=int, choices=[-1, 0, 1], default=0,
                        help="LOD offset. Negative selects finer shadow geometry where available.")
    parser.add_argument("--surface", choices=["all", "ground", "water"], default="all")
    args = parser.parse_args()
    if args.width is not None and not (64 <= args.width <= 6144 and args.width % 4 == 0):
        parser.error("Expected a width divisible by four from 64 to 6144")
    if not all(1 <= i <= 65536 for i in [args.samples, args.sun_samples, args.probe_rays]):
        parser.error("Expected sample counts in [1, 65536]")
    if not (1 <= args.threads <= 256 and 0 <= args.sun_radius <= 45):
        parser.error("Invalid thread count or solar radius")
    start = time.monotonic()
    scene = json.loads((args.source / "scene.json").read_text())
    index = json.loads((args.materials / "index.json").read_text())
    light = next(a for a in scene["actors"] if a["cls"] == "DirectionalLight")
    sun = unit(np.asarray(args.sun) if args.sun else -world(light["forward"]))
    models, lookup, choices = load_meshes(args.source, scene, index["materials"], args.detail)
    records, static = placements(args.source, scene, lookup)
    heights, weights = terrain(args.source)
    west, south, step, _, deep = geometry_header(weights)
    nx, nz = heights.shape[1]-1, heights.shape[0]-1
    cove = weights.shape[-1] == 5
    if not cove and args.surface == "water":
        parser.error("This landscape has no water plane")
    if cove and index["landscape"]["fields"] != ["coast", "sand", "cliff", "ocean", "grass"]:
        raise ValueError("Unexpected Cove landscape material order")
    tide = scene["water"]["z"]*.01 if cove else None
    props, maps, masks = materials(args.materials, index)
    tris = np.array([len(f) for v, f in models])
    expanded = int(tris[records["model"]].sum())
    width = args.width or (4096 if cove else 3072)
    size = (width, round(width*nz/nx))
    print(f"{len(models)} models, {len(records):,} placements, {expanded:,} instanced triangles",
          flush=True)
    header = (width, args.samples, args.sun_samples, args.threads,
              args.probe_rays, sun, args.sun_radius)
    args.output.mkdir(parents=True, exist_ok=True)
    info = dict(size=size, sunToward=sun.tolist(), sunRadiusDegrees=args.sun_radius,
                sunAzimuthDegrees=math.degrees(math.atan2(sun[2], sun[0])) % 360,
                sunElevationDegrees=math.degrees(math.asin(sun[1])),
                azimuthConvention="degrees from +X toward +Z in the horizontal XZ plane",
                sunSource="override" if args.sun else light["name"], tideY=tide,
                hemisphereSamples=args.samples, sunSamples=args.sun_samples,
                probeRaysPerPoint=args.probe_rays, models=len(models), placements=len(records),
                staticPlacements=static, binaryInstances=len(records)-static,
                uniqueTriangles=int(tris.sum()), instancedTriangles=expanded,
                terrainTriangles=2*nx*nz, cutoutLayers=len(masks),
                placementOrder="Visible art meshes in scene order, then instances.bin",
                placementData="Little-endian float32 normalized visibility in sky.f32 and sun.f32",
                originXZ=[west, south], extentXZ=[nx*step, nz*step],
                uv="(worldXZ-originXZ)/extentXZ, clamp to edge, top-left origin, no flip",
                encoding={"r": "cosine-weighted sky visibility over the upper hemisphere",
                          "g": "direct solar visibility without normal cosine",
                          "b": "square root of 1-bounce diffuse directional irradiance ratio",
                          "a": "2 m ambient visibility with smooth falloff"},
                shadowLods=dict(collections.Counter(choices.values())))
    if cove:
        info.update(deepBelowY=deep, deepSamples=min(48, args.samples),
                    deepSunSamples=min(32, args.sun_samples),
                    deepException="Within 8 m of geometry and projected shadow bounds")
    surfaces = ["ground", "water"] if cove else ["ground"]
    for surface in surfaces:
        if args.surface not in ["all", surface]:
            continue
        water = surface == "water"
        name = "water" if water else "atlas"
        print(f"Tracing {surface} {size[0]}×{size[1]}, sun toward {sun}", flush=True)
        data = pack_scene(header, models, records, heights, weights, props, maps, masks,
                          tide=tide if water else None)
        image, sky, solar = trace(args.helper, data, width, len(records))
        del data
        out = args.output / (name+".webp")
        if not water:
            print(f"Sky coefficient median {np.median(sky):.3f}", flush=True)
            sky.tofile(args.output / "sky.f32")
            solar.tofile(args.output / "sun.f32")
        print(f"Encoding {out}", flush=True)
        save_image(out, image)
        meta = {**info, "surface": surface, "file": out.name}
        (args.output / (name+"-info.json")).write_text(json.dumps(meta, indent=1) + "\n")
        print(f"Wrote {out} ({out.stat().st_size:,} bytes) in {time.monotonic()-start:.1f}s", flush=True)


if __name__ == "__main__":
    main()
