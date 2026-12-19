#!/usr/bin/env python3
"""Bake original local lights and emissive mesh patches into a companion HDR atlas."""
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

from lightmap import (cross2, geometry, pack, priorities, reflectances, scene_buffer,
                      triangle_area, unit, world)


def lamp(p, rgb, reach, radius=0., direction=None, up=None, width=0., height=0.,
         inner=0., outer=45., patch=False):
    """Shape, position, intensity and basis, followed by falloff controls."""
    if np.max(rgb) <= 0:
        return None
    if reach <= 0 or np.min(rgb) < 0 or radius < 0:
        raise ValueError("Invalid local light bounds, intensity or radius")
    rect = width > 0 and height > 0
    kind = 3 if patch else 1 if rect else 2 if direction is not None else 0
    if kind == 2 and not 0 <= inner <= outer <= 180:
        raise ValueError("Expected 0 <= inner <= outer <= 180")
    front = unit(np.asarray(direction if direction is not None else [0., -1., 0.]))
    if up is None or abs(np.dot(front, unit(np.asarray(up)))) > .9999:
        up = [0., 1., 0.] if abs(front[1]) < .99 else [1., 0., 0.]
    right = unit(np.cross(front, up))
    vert = np.cross(right, front)
    values = np.asarray([kind, *p, *rgb, *front, *(right * (.5*width)),
                         *(vert * (.5*height)), reach, radius,
                         math.cos(math.radians(inner)), math.cos(math.radians(outer))],
                        dtype="<f4")
    if len(values) != 20 or not np.isfinite(values).all():
        raise ValueError("Invalid light data")
    return values


def original_lights(scene, gain):
    for a in scene["actors"]:
        if a["cls"] not in ("RectLight", "SpotLight", "PointLight") or not a["visible"]:
            continue
        props = a["settings"]
        rgb = (np.array(props["light_color"][:3]) / 255.)**2
        intensity = props["intensity"] * gain * (.70 if a["cls"] == "RectLight" else 1.)
        yield lamp(world(a["p"]), rgb * intensity, props["attenuation_radius"]*.01,
                   props.get("source_radius", 0)*.01,
                   world(a["forward"]) if a["cls"] != "PointLight" else None,
                   world(a["up"]), props.get("source_width", 0)*.01,
                   props.get("source_height", 0)*.01,
                   props.get("inner_cone_angle", 0), props.get("outer_cone_angle", 45))


def added_lights(config):
    for spec in config.get("lights", []):
        if float(spec["power"]) == 0:
            continue
        yield lamp(spec["p"], np.asarray(spec["color"]) * spec["power"], spec["range"],
                   spec.get("radius", 0), spec.get("direction"), spec.get("up"),
                   spec.get("width", 0), spec.get("height", 0),
                   spec.get("inner", 0), spec.get("outer", 45))


def clip_pixel(weights, gradient):
    """Clip a unit texel square to three UV half-planes and find its area centroid."""
    polygon = [(-.5, -.5), (.5, -.5), (.5, .5), (-.5, .5)]
    for offset, (gx, gy) in zip(weights, gradient):
        clipped = []
        x, y = polygon[-1]
        a = offset + gx*x + gy*y
        for u, v in polygon:
            b = offset + gx*u + gy*v
            if (a < 0) != (b < 0):
                t = a/(a-b)
                clipped.append((x + t*(u-x), y + t*(v-y)))
            if b >= 0:
                clipped.append((u, v))
            x, y, a = u, v, b
        if len(clipped) < 3:
            return 0., weights
        polygon = clipped
    area2 = cx = cy = 0.
    x, y = polygon[-1]
    for u, v in polygon:
        cross = x*v-y*u
        area2 += cross
        cx += (x+u)*cross
        cy += (y+v)*cross
        x, y = u, v
    if area2 < 1e-12:
        return 0., weights
    centroid = np.array([cx, cy]) / (3*area2)
    return area2*.5, weights + gradient @ centroid


def emitting_samples(triangles, emission):
    """Integrate sparse luminous texels over original tiled and mirrored UVs.

    Interior texels have unit area in texture space. Clip boundary texels to
    prevent shared diagonals counting twice, preserving even subpixel strips.
    """
    h, w, _ = emission.shape
    uv = triangles[..., 6:8].astype(float) * [w, h]
    a, b, c = uv.transpose(1, 0, 2)
    lo, hi = uv.min(axis=1), uv.max(axis=1)
    det = cross2(b-a, c-a)
    safe = np.where(np.abs(det) > 1e-11, det, 1.)[:, None]
    db = (c-a)[:, ::-1] * [1., -1.] / safe
    dc = (b-a)[:, ::-1] * [-1., 1.] / safe
    gradients = np.stack([-db-dc, db, dc], axis=1)
    margin = .5*np.abs(gradients).sum(axis=2)
    yy, xx = np.where(np.max(emission, axis=2) > .0005)
    pts = np.stack([xx+.5, yy+.5], axis=1)
    chunks = []
    for u in range(math.floor(lo[:, 0].min()/w), math.ceil(hi[:, 0].max()/w)):
        for v in range(math.floor(lo[:, 1].min()/h), math.ceil(hi[:, 1].max()/h)):
            xy = pts + [u*w, v*h]
            x = xy[:, 0, None]
            y = xy[:, 1, None]
            for start in range(0, len(uv), 512):
                l, r = lo[start:start+512], hi[start:start+512]
                pi, fi = np.nonzero((x+.5 > l[:, 0]) & (x-.5 < r[:, 0]) &
                                    (y+.5 > l[:, 1]) & (y-.5 < r[:, 1]))
                fi = fi + start
                valid = np.abs(det[fi]) > 1e-11
                pi, fi = pi[valid], fi[valid]
                p = xy[pi] - a[fi]
                wb = cross2(p, c[fi]-a[fi])/det[fi]
                wc = cross2(b[fi]-a[fi], p)/det[fi]
                weights = np.stack([1.-wb-wc, wb, wc], axis=1)
                inside = np.all(weights + margin[fi] > 0, axis=1)
                if not inside.any():
                    continue
                pi, fi, weights = pi[inside], fi[inside], weights[inside]
                area = np.ones(len(fi))
                for i in np.flatnonzero(np.any(weights < margin[fi], axis=1)):
                    area[i], weights[i] = clip_pixel(weights[i], gradients[fi[i]])
                good = area > 0.
                if good.any():
                    chunks.append((fi[good], pi[good], weights[good], area[good]))
    if not chunks:
        return None
    faces, indices, bary, area = (np.concatenate(part) for part in zip(*chunks))
    fractions = area / (.5*np.abs(det[faces]))
    return faces, bary, fractions, emission[yy[indices], xx[indices]]


def patch(position, normal, radiance_area, area):
    # A finite disk subtends a bounded solid angle even at close distances.
    # Limit support where a patch contributes less than ~half an output step.
    reach = np.clip(np.sqrt(np.max(radiance_area)/(.0005*math.pi)), .15, 9.)
    return lamp(position + .0015*normal, radiance_area, reach,
                radius=math.sqrt(area / math.pi), direction=normal, patch=True)


def mesh_patches(tris, samples, gain):
    faces, weights, fractions, rgb = samples
    v = tris[faces, :, :3].astype(float)
    pos = np.einsum("ni,nij->nj", weights, v)
    normal = np.cross(v[:, 1]-v[:, 0], v[:, 2]-v[:, 0])
    area = triangle_area(v) * fractions
    normal /= np.maximum(np.linalg.norm(normal, axis=1)[:, None], 1e-20)
    # Merge pixels in the same small spatial and angular bin, never across
    # actors. Weight positions by emitted intensity to retain bright centers.
    key = np.concatenate([np.floor(pos/.14), np.rint(normal*1.5)], axis=1).astype(int)
    _, group = np.unique(key, axis=0, return_inverse=True)
    colors = rgb * (gain * area[:, None])
    lum = colors.max(axis=1)

    def merged(vec):
        return np.stack([np.bincount(group, col) for col in vec.T], axis=1)

    total = np.bincount(group, area)
    flux = np.bincount(group, lum)
    color = merged(colors)
    centers = merged(pos*lum[:, None]) / np.maximum(flux[:, None], 1e-15)
    axes = merged(normal*lum[:, None])
    for i in np.flatnonzero(flux > .000015):
        yield patch(centers[i], unit(axes[i]), color[i], total[i])


def box_patches(tris, color):
    """Subdivide the thin planar emitting faces of strip lights and indicators."""
    for side in range(0, len(tris), 2):
        v = tris[side:side+2, :, :3].reshape(-1, 3).astype(float)
        corners = np.unique(v, axis=0)
        edges = corners[1:] - corners[0]
        u, v = edges[np.argsort(np.linalg.norm(edges, axis=1))[:2]]
        nx, ny = max(1, math.ceil(np.linalg.norm(u)/.22)), max(1, math.ceil(np.linalg.norm(v)/.22))
        area = np.linalg.norm(np.cross(u, v))/(nx*ny)
        if np.max(color)*area < .000015:
            continue
        for i in range(nx):
            for j in range(ny):
                center = corners[0] + u*((i+.5)/nx) + v*((j+.5)/ny)
                yield patch(center, tris[side, 0, 3:6], color*area, area)


def emissive_lights(items, materials, gain):
    if gain <= 0:
        return
    index = json.loads((materials / "index.json").read_text())
    layers = {entry["material"]: entry for entry in index["layers"] if entry["hasEmission"]}
    lookup = np.arange(256, dtype=np.float32) / 255.
    lookup = np.where(lookup <= .04045, lookup/12.92, ((lookup+.055)/1.055)**2.4)

    @functools.lru_cache(maxsize=2)
    def emission(path):
        return lookup[np.asarray(Image.open(path).convert("RGB"))]

    cache = {}
    for item in items:
        name = item["actor"]["materials"][0].rsplit("/", 1)[-1]
        special = index["special"].get(name)
        if special and special.get("emissionGain", 0) > 0:
            factor = special["emissionGain"] * gain
            if special.get("sineHz"):
                factor /= math.pi  # Mean positive half of the flicker cycle.
            yield from box_patches(item["tris"], np.array(special["color"])*factor)
        elif name in layers:
            entry = layers[name]
            reverse = np.prod(item["actor"]["s"]) < 0
            key = (item["model"], name, reverse)
            if key not in cache:
                cache[key] = emitting_samples(item["tris"], emission(materials / entry["c"]))
            if cache[key] is not None:
                yield from mesh_patches(item["tris"], cache[key], entry["emissionGain"] * gain)

def integrate_local(helper, items, maps, size, lights, samples, area_samples,
                    patch_samples, threads, bounce=True):
    data = scene_buffer(items, maps, size, (0., 1., 0.), 0., samples, area_samples, threads)
    data.extend(struct.pack("<3I", len(lights), patch_samples, int(bounce)))
    data.extend(np.asarray(lights, dtype="<f4").tobytes())
    payload = subprocess.run([str(helper.resolve())], input=data, stdout=subprocess.PIPE,
                             check=True).stdout
    return np.frombuffer(payload, dtype=np.uint8).reshape(size, size, 3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=Path("../lab"))
    parser.add_argument("--materials", type=Path, default=Path("../materials"))
    parser.add_argument("--helper", type=Path, default=Path(__file__).with_name("trace-local"))
    parser.add_argument("--lights", type=Path, help="Optional light overrides and extra emitters")
    parser.add_argument("--atlas", type=Path, default=Path("."),
                        help="Directory holding atlas.json and atlas-info.json")
    parser.add_argument("--output", type=Path, default=Path("."))
    parser.add_argument("--samples", type=int, default=192, help="secondary rays per texel")
    parser.add_argument("--area-samples", type=int, default=96, help="shadow rays per local light")
    parser.add_argument("--patch-samples", type=int, default=8, help="shadow rays per emitter patch")
    parser.add_argument("--threads", type=int, default=8)
    parser.add_argument("--direct-only", action="store_true", help="skip the diffuse bounce")
    args = parser.parse_args()
    if not all(1 <= i <= 65536 for i in (args.samples, args.area_samples, args.patch_samples)):
        parser.error("Sample counts must be in [1, 65536]")
    if not 1 <= args.threads <= 256:
        parser.error("Thread count must be in [1, 256]")
    start = time.monotonic()
    config = json.loads(args.lights.read_text()) if args.lights else {}
    scene = json.loads((args.source / "scene.json").read_text())
    size = int(json.loads((args.atlas / "atlas-info.json").read_text())["size"])
    items = list(geometry(args.source, scene))
    priorities(items, scene)
    layout = pack(items, size)
    if layout != json.loads((args.atlas / "atlas.json").read_text()):
        raise ValueError("Selected atlas has different geometry or chart layout")
    # Keep glass in the day layout, but let warm window lights pass through it.
    solid = [i for i in items if i["actor"]["materials"][0].rsplit("/", 1)[-1] != "Glass"]
    if any(item["rect"][2] for item in items if item["actor"]["materials"][0].endswith("/Glass")):
        raise ValueError("Expected glass to be a non-receiving occluder")
    original_gain = float(config.get("originalGain", 325))
    mesh_gain = float(config.get("emissiveGain", 37))
    sources = {"original": original_lights(scene, original_gain), "extra": added_lights(config),
               "patches": emissive_lights(solid, args.materials, mesh_gain)}
    groups = {name: [l for l in lights if l is not None] for name, lights in sources.items()}
    counts = {name: len(lights) for name, lights in groups.items()}
    lights = [l for cluster in groups.values() for l in cluster]
    print(f"Local lights {counts}, {len(items)-len(solid)} glass actors excluded", flush=True)
    maps = reflectances(solid, args.materials, rgb=True)
    result = integrate_local(args.helper, solid, maps, size, lights, args.samples,
                             args.area_samples, args.patch_samples, args.threads,
                             bounce=not args.direct_only)
    args.output.mkdir(parents=True, exist_ok=True)
    out = args.output / "local.webp"
    print(f"Encoding {np.count_nonzero(result.max(axis=2)):,} nonblack texels", flush=True)
    Image.fromarray(result).save(out, lossless=True, quality=100, method=5, exact=True)
    if not np.array_equal(np.asarray(Image.open(out).convert("RGB")), result):
        raise RuntimeError("Lossless WebP failed round-trip")
    meta = dict(size=size, layout="atlas.json", originalGain=original_gain,
                emissiveGain=mesh_gain, lamps=counts, transparentGlass=len(items)-len(solid),
                diffuseBounces=int(not args.direct_only),
                hemisphereSamples=0 if args.direct_only else args.samples,
                areaSamples=args.area_samples, patchSamples=args.patch_samples,
                encoding="Linear white receiver diffuse radiance = (exp2(rgb*14.0)-1.0)/32.0",
                clippedValues=int(np.count_nonzero(result == 255)))
    (args.output / "local-info.json").write_text(json.dumps(meta, indent=1) + "\n")
    print(f"Wrote {out} ({out.stat().st_size:,} bytes) in {time.monotonic()-start:.1f}s")


if __name__ == "__main__":
    main()
