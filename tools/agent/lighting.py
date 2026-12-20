"""Static visibility, one diffuse bounce, lamp illumination and local HDR captures.

Each shared mesh gets one non-overlapping UV1 chart layout. Its placed copies
share vertices but have different tiles. Ray casting and UV interpolation use
Embree. The renderer consumes the same RGBA and log-RGB formats as Lower Sector.
"""

from pathlib import Path
import json
import math
import os
import subprocess
import tempfile

import numpy as np
from PIL import Image
from scipy.ndimage import distance_transform_edt
from scipy.spatial.transform import Rotation


def _unit(a):
    return a / np.maximum(1e-12, np.linalg.norm(a, axis=-1, keepdims=True))


def _rotation(actor):
    return Rotation.from_euler("YXZ", actor[[7, 6, 8]], degrees=True).as_matrix()


def _scene(points, faces):
    from embreex.rtcore_scene import EmbreeScene
    from embreex.mesh_construction import TriangleMesh

    bvh = EmbreeScene()
    TriangleMesh(
        bvh, np.ascontiguousarray(points, dtype="f"), np.ascontiguousarray(faces, dtype="I")
    )
    return bvh


def _unwrap(vertices, indices, edge):
    import xatlas

    mesh = np.asarray(vertices, dtype="<f4")
    faces = np.asarray(indices)
    if (
        mesh.ndim != 2
        or mesh.shape[1] != 12
        or not len(mesh)
        or not np.isfinite(mesh).all()
        or faces.size == 0
        or faces.dtype.kind not in "ui"
        or faces.min() < 0
        or faces.max() >= len(mesh)
    ):
        raise ValueError("Invalid surface mesh for lightmap bake")
    faces = np.ascontiguousarray(faces.reshape(-1, 3), dtype="I")
    tri = mesh[faces, :3]
    area = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    faces = faces[np.any(area != 0, axis=1)]
    if not len(faces):
        raise ValueError("Cannot unwrap a mesh with zero surface area")
    atlas = xatlas.Atlas()
    atlas.add_mesh(np.ascontiguousarray(mesh[:, :3]), faces)
    options = xatlas.PackOptions()
    options.resolution = edge
    options.padding = 2
    options.bilinear = True
    atlas.generate(pack_options=options)
    if atlas.atlas_count != 1 or min(atlas.width, atlas.height) < 1:
        raise ValueError("Cannot fit automatic UV islands. Split the mesh into smaller pieces.")
    mapping, faces, uv = atlas[0]
    # Seams split vertices. Keep all the original material, tangent and UV0 data.
    mesh = mesh[mapping].copy()
    mesh[:, 8:10] = uv
    return mesh, faces.copy()


def _raster(mesh, faces, edge):
    # Intersect orthographic rays with UV triangles to get texel-centre
    # barycentrics. This handles duplicate seam vertices and shared edges.
    uv = np.column_stack((mesh[:, 8:10], np.zeros(len(mesh))))
    plane = _scene(uv, faces)
    y, x = np.indices((edge, edge))
    pos = np.column_stack(
        ((x.ravel() + 0.5) / edge, (y.ravel() + 0.5) / edge, np.ones(edge * edge))
    )
    hit = plane.run(pos.astype("f"), np.tile(np.array([0, 0, -1], "f"), (len(pos), 1)), output=1)
    valid = hit["primID"] >= 0
    if not valid.any():
        raise ValueError("No UV coverage. Increase the requested lightmap resolution.")
    u, v = hit["u"][valid], hit["v"][valid]
    weights = np.column_stack((1 - u - v, u, v))
    face = hit["primID"][valid]
    # A two-texel guard band is extended by the nearest chart. Each tile
    # gets its own dilation so neighbours never leak across actor boundaries.
    nearest = distance_transform_edt(
        ~valid.reshape(edge, edge), return_distances=False, return_indices=True
    )
    pixels = np.cumsum(valid, dtype="i") - 1
    return face, weights, pixels.reshape(edge, edge)[tuple(nearest)]


def _material_colors(pack, dest):
    """Mean linear reflected and self-emitted colors, excluding metal Fresnel."""

    def rgb(name):
        path = (dest / name).resolve()
        if not path.is_relative_to(dest.resolve()):
            raise ValueError("Lightmap source is outside the build directory")
        with Image.open(path) as im:
            s = np.asarray(im.convert("RGB").resize((64, 64)), dtype="f") / 255.0
        return np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4).mean((0, 1))

    out = []
    for m in pack["materials"]:
        color = np.asarray(m[:3])
        emission = color * m[7]
        metal = m[6]
        if m[3] >= 0:
            layer = pack["layers"][int(m[3])]
            color = color * rgb(layer["a"])
            emission = rgb(layer["c"]) * m[7] if m[7] else np.zeros(3)
            path = (dest / layer["b"]).resolve()
            if not path.is_relative_to(dest.resolve()):
                raise ValueError("Metal map is outside the build directory")
            with Image.open(path) as im:
                metal *= np.asarray(im.convert("RGBA").getchannel("A")).mean() / 255.0
        out.append(np.r_[np.clip(color * (1 - metal), 0, 1), emission])
    return np.asarray(out, dtype="f")


def _lamp_light(scene, lamps, p, n):
    """Lambertian direct irradiance including visibility to each static source."""
    radiance = np.zeros_like(p)
    for a in lamps:
        delta = a[3:6] - p
        d2 = np.sum(delta**2, axis=1)
        cosine = np.sum(delta * n, axis=1)
        near = (cosine > 0) & (d2 < a[27] ** 2)
        if not near.any():
            continue
        d2 = d2[near]
        length = np.sqrt(d2)
        ray = delta[near] / length[:, None]
        cutoff = (1 - (d2 / a[27] ** 2) ** 2) ** 2
        flags = int(a[2])
        if flags & (256 | 512):
            c = ray @ _rotation(a)[:, 2]
            if flags & 256:
                side = math.cos(math.radians(np.clip(a[9], 1, 89)))
                t = np.clip((c - side) / (0.72 * (1 - side)), 0, 1)
                cutoff *= t * t * (3 - 2 * t)
            else:
                cutoff *= np.maximum(0, c)
        hit = np.inf if flags & 4 else scene.run(p[near], np.ascontiguousarray(ray, "f"), query="DISTANCE")
        flux = cosine[near] / length * (hit >= length) * cutoff / ((0.18 + d2) * math.pi)
        radiance[near] += flux[:, None] * (a[12:15] ** 2 * a[17])
    return radiance


def _trace(scene, sun, lamps, reflectance, origin, n, samples, rng, local, eps, sun_shadows=True):
    """Trace stratified cosine samples, plus four directions over the sun disk."""
    count = len(origin)
    phase = rng.random(count) * (2 * math.pi)
    basis = np.eye(3)[np.argmin(np.abs(n), axis=1)]
    u = _unit(np.cross(basis, n))
    v = np.cross(n, u)
    axis = np.eye(3)[np.argmin(np.abs(sun))]
    a = _unit(np.cross(axis, sun))
    b = np.cross(sun, a)
    sun_visibility = np.zeros(count) if sun_shadows else np.ones(count)
    for i in range(4 if sun_shadows else 0):
        angle = phase + i * 2.39996323
        spread = math.sqrt((i + 0.5) / 4) * 0.00465
        direction = sun + spread * (np.cos(angle)[:, None] * a + np.sin(angle)[:, None] * b)
        sun_visibility += 0.25 * (scene.run(origin, direction.astype("f")) < 0)

    blocked_sky = np.zeros(count)
    blocked_local = np.zeros(count)
    bounce = np.zeros(count)
    lamp_bounce = np.zeros_like(origin)
    offset = rng.random(count)
    for i in range(samples):
        r2 = (i + offset) / samples
        radius = np.sqrt(r2)
        angle = phase + i * 2.39996323
        ray = (
            n * np.sqrt(1 - r2)[:, None]
            + u * (radius * np.cos(angle))[:, None]
            + v * (radius * np.sin(angle))[:, None]
        ).astype("f")
        hit = scene.run(origin, ray, output=1)
        mask = hit["primID"] >= 0
        if not mask.any():
            continue
        distance = hit["tfar"][mask]
        blocked_sky += mask & (ray[:, 1] > 0)
        blocked_local[mask] += np.maximum(0, 1 - distance * 0.5) ** 2
        # The surface visible along a bounce ray faces the receiver.
        other = _unit(hit["Ng"][mask])
        other[np.sum(other * ray[mask], axis=1) > 0] *= -1
        p = origin[mask] + ray[mask] * distance[:, None] + eps * other
        color = reflectance[hit["primID"][mask]]
        visible = scene.run(p, np.tile(sun, (len(p), 1))) < 0 if sun_shadows else True
        lum = color[:, :3] @ np.array([0.2126, 0.7152, 0.0722])
        bounce[mask] += np.maximum(other @ sun, 0) * visible * lum
        if local:
            lamp_bounce[mask] += _lamp_light(scene, lamps, p, other) * color[:, :3] + color[:, 3:]

    sky = (1 + n[:, 1]) * 0.5 - blocked_sky / samples
    visibility = np.column_stack(
        (sky, sun_visibility, np.sqrt(bounce / samples), 1 - blocked_local / samples)
    )
    transfer = np.rint(255 * np.clip(visibility, 0, 1)).astype("u1")
    transfer[:, 3] = np.maximum(1, transfer[:, 3])
    if not local:
        return transfer, None
    direct = _lamp_light(scene, lamps, origin, n)
    rgb = np.log2(1 + 32 * (direct + lamp_bounce / samples)) / 14
    return transfer, np.rint(255 * np.clip(rgb, 0, 1)).astype("u1")


def _save(image, dest, files):
    name = f"lighting-{len(files):03d}.png"
    Image.fromarray(image).save(dest / name)
    files.append(name)


def bake(world, pack: dict, dest: Path, *, resolution: int = 128, samples: int = 16,
         moving_indices=()):
    """Fill pack.lightmaps, pack.instances and UV1 before writing the SCWORLD."""
    try:
        import embreex.rtcore_scene  # noqa: F401
        import xatlas  # noqa: F401
    except ImportError as exc:
        raise ValueError(
            "Install the optional bake wheels with pip install xatlas embreex"
        ) from exc
    if type(resolution) is not int or not 16 <= resolution <= 1024:
        raise ValueError("Lightmap resolution must be an integer from 16 to 1024")
    if type(samples) is not int or not 1 <= samples <= 1024:
        raise ValueError("Lighting samples must be an integer from 1 to 1024")
    if pack.get("lightmaps"):
        raise ValueError("Bake from the unlit source pack, not a previously baked atlas")
    dest = Path(dest)
    dest.mkdir(exist_ok=True, parents=True)
    receivers = []
    lamps = []
    moving_light = False
    for index, actor in enumerate(world.items):
        if int(actor[2]) & (1 | 1024):  # hidden or glass
            continue
        moving = index in moving_indices or actor[19] == 2 or actor[23] != 0
        if actor[1] == 15 and actor[17] > 0:
            lamps.append(actor)
            moving_light |= moving
        if actor[1] >= 100 and not moving:
            receivers.append(actor)
    if not receivers:
        raise ValueError("No static surface actors to bake. Place a mesh or add a floor.")
    colors = _material_colors(pack, dest)
    kinds = {int(a[1]) for a in receivers}
    charts, revised = {}, {}
    points, faces, materials = [], [], []
    count = 0
    for key, (kind, vert, ix) in world.meshes.items():
        if kind in kinds:
            mesh, indices = _unwrap(vert, ix, resolution)
            revised[key] = (kind, mesh, indices)
            charts[kind] = mesh, indices, _raster(mesh, indices, resolution)
    for actor in receivers:
        mesh, indices, _ = charts[int(actor[1])]
        ids = mesh[indices[:, 0], 11].astype(int) - 32
        if (ids < 0).any() or (ids >= len(colors)).any():
            raise ValueError("Lighting requires valid UV surface material indices")
        # No-shadow meshes still receive light.
        if int(actor[2]) & 4:
            continue
        points.append((mesh[:, :3] * actor[9:12]) @ _rotation(actor).T + actor[3:6])
        faces.append(indices + count)
        count += len(mesh)
        tint = colors[ids].copy()
        tint[:, :3] *= actor[12:15]
        materials.append(tint)
    if points:
        geometry = _scene(np.concatenate(points), np.concatenate(faces))
        reflectance = np.concatenate(materials)
    else:
        # A degenerate face keeps an empty Embree scene queryable.
        geometry = _scene(np.zeros((3, 3)), np.array([[0, 1, 2]]))
        reflectance = np.zeros((1, 6))
    local = not moving_light and bool(lamps or np.any(reflectance[:, 3:] > 0))
    tile = resolution + 2
    across = min(math.ceil(math.sqrt(len(receivers))), 2048 // tile)
    per_page = across**2
    if math.ceil(len(receivers) / per_page) * (1 + int(local)) > 256:
        raise ValueError("Too many lightmap layers. Reduce the bake resolution.")
    extent = across * tile
    az, el = np.radians(world.settings[2:4])
    sun = np.array([np.cos(el) * np.sin(az), np.sin(el), -np.cos(el) * np.cos(az)], dtype="f")
    files = []
    instances = {int(x["id"]): dict(x) for x in pack.get("instances", [])}
    rng = np.random.default_rng(42)
    texels = 0
    for index, actor in enumerate(receivers):
        slot = index % per_page
        if not slot:
            transfer = np.zeros((extent, extent, 4), dtype="u1")
            if local:
                lighting = np.zeros((extent, extent, 3), dtype="u1")
        mesh, indices, (face, weights, nearest) = charts[int(actor[1])]
        count = len(face)
        texels += count
        sky = np.empty((count, 4), dtype="u1")
        if local:
            lamps_rgb = np.empty((count, 3), dtype="u1")
        rotation = _rotation(actor)
        p = (mesh[:, :3] * actor[9:12]) @ rotation.T + actor[3:6]
        normal = _unit(mesh[:, 3:6] / actor[9:12] @ rotation.T)
        eps = max(0.0001, float(np.max(np.abs(p))) * 1.0e-6)
        for start in range(0, count, 32768):
            batch = slice(start, start + 32768)
            tri = indices[face[batch]]
            w = weights[batch]
            n = _unit(np.einsum("ni,nij->nj", w, normal[tri]))
            origin = np.einsum("ni,nij->nj", w, p[tri]) + n * eps
            rgba, rgb = _trace(
                geometry,
                sun,
                lamps,
                reflectance,
                origin.astype("f"),
                n.astype("f"),
                samples,
                rng,
                local,
                eps,
                sun_shadows=pack.get("shot", {}).get("sunShadows", True),
            )
            sky[batch] = rgba
            if local:
                lamps_rgb[batch] = rgb
        x, y = slot % across * tile, slot // across * tile
        rect = [(x + 1) / extent, (y + 1) / extent, resolution / extent, resolution / extent]
        region = np.s_[y : y + tile, x : x + tile]
        src = np.pad(nearest, 1, mode="edge")
        transfer[region] = sky[src]
        if local:
            lighting[region] = lamps_rgb[src]
        actor_id = int(actor[0])
        row = instances.setdefault(actor_id, {"id": actor_id, "refs": []})
        row.update(rect=rect, map=len(files), local=local)
        if slot + 1 == per_page or index + 1 == len(receivers):
            _save(transfer, dest, files)
            if local:
                _save(lighting, dest, files)

    world.meshes.update(revised)
    pack.update(lightmaps=files, instances=list(instances.values()))
    return dict(
        resolution=resolution,
        samples=samples,
        receivers=len(receivers),
        texels=texels,
        layers=len(files),
        lightmaps=files,
        size=extent,
        lights=len(lamps) if local else 0,
        local=local,
        warnings=["Moving light detected. Local diffuse lighting stays dynamic."]
        if moving_light
        else [],
    )


def capture(html: Path, destination: Path, *, position=None, edge: int = 128, samples: int = 64):
    """Bake a box-projected, six-level HDR cube via the real WebGL renderer."""
    html = Path(html).resolve(strict=True)
    destination = Path(destination).resolve()
    if type(edge) is not int or edge not in (128, 192, 256):
        raise ValueError("Reflection edge must be 128, 192 or 256")
    if type(samples) is not int or not 16 <= samples <= 4096:
        raise ValueError("Reflection samples must be an integer from 16 to 4096")
    if position is not None:
        if len(position) != 3 or not all(math.isfinite(x) and abs(x) <= 5000 for x in position):
            raise ValueError("Use finite reflection probe XYZ coordinates within ±5000 metres")
        position = [float(x) for x in position]
    destination.parent.mkdir(exist_ok=True, parents=True)
    helper = Path(__file__).with_name("lighting_capture.cjs")
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        target = Path(tmp) / "probe.scre"
        request = dict(
            html=str(html), destination=str(target), position=position, edge=edge, samples=samples
        )
        result = subprocess.run(
            ["node", str(helper)],
            input=json.dumps(request),
            encoding="utf-8",
            capture_output=True,
            timeout=300,
        )
        if result.returncode:
            raise ValueError("Reflection capture failed: " + result.stderr[-2048:].strip())
        stats = json.loads(result.stdout)
        os.replace(target, destination)
        return stats
