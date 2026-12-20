"""Translate a named scene into Schwartz geometry, surface tables and inspection metadata."""

import math
import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

from tools.surface_cook import World, actor, box, camera, normalize, vertices
from .project import (
    ACTIONS,
    BODIES,
    PRIMITIVES,
    asset_path,
    digest,
    inside,
    number,
    read,
    validate_actor,
    vector,
)


def primitive(kind):
    if kind == "box":
        return box(np.zeros(3), np.full(3, 0.5))
    # Unit diameter around Y. Split the UV seam and cylinder caps.
    count = 48
    rows = 24 if kind == "sphere" else 1
    pos, norm, uv, tan, faces = [], [], [], [], []

    def add(xyz, n, tex, t):
        pos.append(xyz)
        norm.append(n)
        uv.append(tex)
        tan.append([*t, 1])

    for j in range(rows + 1):
        a = (j / rows - 0.5) * math.pi
        r, h = (math.cos(a), math.sin(a)) if rows > 1 else (1, 2 * j - 1)
        for i in range(count + 1):
            b = i / count * 2 * math.pi
            x, z = math.cos(b), math.sin(b)
            add(
                [r * x / 2, h / 2, r * z / 2],
                [r * x, h if rows > 1 else 0, r * z],
                [i / count, 1 - j / rows],
                [-z, 0, x],
            )
            if i < count and j < rows:
                k = j * (count + 1) + i
                m = k + count + 1
                if rows == 1 or j > 0:
                    faces.append([k, m, k + 1])
                if rows == 1 or j < rows - 1:
                    faces.append([k + 1, m, m + 1])
    if rows == 1:
        for side in (-1, 1):
            k = len(pos)
            add([0, side / 2, 0], [0, side, 0], [0.5, 0.5], [1, 0, 0])
            for i in range(count):
                x, z = math.cos(i / count * math.tau) / 2, math.sin(i / count * math.tau) / 2
                add([x, side / 2, z], [0, side, 0], [0.5 + x, 0.5 - z * side], [1, 0, 0])
                face = [k, k + 1 + i, k + 1 + (i + 1) % count]
                faces.append(face[::-1] if side > 0 else face)
    return dict(
        POSITION=np.array(pos),
        NORMAL=np.array(norm),
        TANGENT=np.array(tan),
        TEXCOORD_0=np.array(uv),
    ), np.array(faces)


def mirror_x(v, ix):
    """Reflect position, tangent frame and winding together for negative-scale UE instances."""
    n = v[:, 3:6].astype(float)
    up = np.where(abs(n[:, 2:]) < 0.95, [0, 0, 1], [0, 1, 0])
    u = normalize(np.cross(up, n))
    angle = abs(v[:, 10:11]) - 4.0
    tangent = np.cos(angle) * u + np.sin(angle) * np.cross(n, u)
    data = dict(
        POSITION=v[:, :3],
        NORMAL=n,
        TANGENT=np.column_stack((tangent, np.sign(v[:, 10]))),
        TEXCOORD_0=v[:, 6:8],
        TEXCOORD_1=v[:, 8:10],
    )
    mirrored, faces = vertices(data, ix.reshape(-1, 3), 0, sign=(-1, 1, 1), tangent_sign=1)
    mirrored[:, 11] = v[:, 11]
    return mirrored, faces


def bounds(points):
    return [points.min(axis=0).tolist(), points.max(axis=0).tolist()]


def assemble(root, doc, dest):
    world = World()
    world.settings[0] = 3.0 if doc.get("terrain") == "void" else 2.0
    world.settings[27] = float(doc.get("terrain") == "void")
    world.settings[7] = 0.0008
    for field, i, lo, hi in [
        ("azimuth", 2, -360, 360),
        ("elevation", 3, -90, 90),
        ("power", 4, 0, 100),
        ("ambient", 6, 0, 16),
        ("fog", 7, 0, 100),
        ("fogHeight", 8, 2, 100000),
        ("exposure", 12, -8, 8),
        ("contrast", 13, 0.01, 4),
        ("saturation", 14, 0, 4),
        ("bloom", 15, 0, 4),
        ("vignette", 16, 0, 1),
    ]:
        if field in doc.get("lighting", {}):
            world.settings[i] = number(doc["lighting"][field], lo, hi, field)
    pack = dict(
        version=1, materials=[], layers=[], images=[], instances=[], decals=[], lightmaps=[]
    )
    cache, mat_ids, metadata = {}, {}, []
    if "shot" in doc.get("unreal", {}) and "ocean" not in doc["unreal"]:
        from .unreal_shot import configure

        configure(world, pack, doc)
    names = set()
    maximum = 0
    layer_ids = {}
    glass = {}

    def surfaces(key, path, data, actor):
        overrides = tuple(actor.get(field) for field in ("roughness", "metallic", "glow"))
        key = (*key, *overrides)
        if key in mat_ids:
            return mat_ids[key]
        start = len(pack["materials"])
        mat_ids[key] = start
        rows = data["materials"]
        if not rows or len(rows) + start > 1024:
            raise ValueError(f"{key} exceeds the surface budget")
        remap = []
        for layer in data["layers"]:
            files = {c: inside(path, layer[c]) for c in "abc"}
            fingerprint = tuple(digest(file) for file in files.values())
            if fingerprint not in layer_ids:
                if len(pack["layers"]) >= 256:
                    raise ValueError("Exceeded 256 distinct texture layers. Split this level.")
                layer_ids[fingerprint] = len(pack["layers"])
                pack["layers"].append(files)
            remap.append(layer_ids[fingerprint])
        for index, record in enumerate(rows):
            pane = data.get("transmission", {}).get(str(index))
            if pane:
                glass[start + index] = (number(pane["opacity"], 0, 1, "opacity"),
                                        number(pane["ior"], 1, 2.5, "index of refraction"))
            m = list(record)
            if len(m) != 12 or not all(type(v) in (int, float) and math.isfinite(v) for v in m):
                raise ValueError(f"Malformed material record in {key}")
            for i, value in enumerate(overrides, 5):
                if value is not None:
                    m[i] = value
            if m[3] != -1:
                if int(m[3]) != m[3] or not 0 <= m[3] < len(data["layers"]):
                    raise ValueError(f"Invalid surface layer in {key}")
                m[3] = remap[int(m[3])]
            pack["materials"].append(m)
        return start

    for a in doc["actors"]:
        validate_actor(a)
        key = a["name"]
        if key in names:
            raise ValueError(f"Duplicate actor {key}")
        names.add(key)
        src = a["asset"]
        pos = np.asarray(a["at"], float)
        size = np.asarray(a.get("scale", [1] * 3))
        rot = a.get("rotation", [0] * 3)
        basis = Rotation.from_euler("YXZ", [rot[1], rot[0], rot[2]], degrees=True).as_matrix()
        color = a.get("color", [1] * 3)
        first = len(world.items)
        points = []
        total = 0
        override = a.get("material")
        layer = None
        if override:
            if override not in doc["materials"]:
                raise ValueError(f"Unknown material {override} on {key}")
            p = asset_path(root, override, True)
            layer = surfaces(("material", override), p, read(inside(p, "material.json")), a)
        if src in ("light", "spawn"):
            parts = [(15 if src == "light" else 16, None, None)]
        else:
            # Emissive radiance uses the surface colour before per-instance tint.
            # Encode coloured primitive lamps on the surface, then leave tint white.
            rgb = (1.0, 1.0, 1.0)
            if src in PRIMITIVES and layer is None and a.get("glow"):
                rgb = tuple(
                    x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in color
                )
                color = [1] * 3
            shape = (
                src,
                override,
                a.get("roughness"),
                a.get("metallic"),
                a.get("glow"),
                rgb,
                bool(a.get("mirror_x")),
            )
            if shape not in cache:
                parts = []
                if src in PRIMITIVES:
                    if layer is None:
                        layer = len(pack["materials"])
                        pack["materials"].append(
                            [
                                *rgb,
                                -1,
                                1,
                                a.get("roughness", 0.46),
                                a.get("metallic", 0),
                                a.get("glow", 0),
                                0,
                                0,
                                1,
                                1,
                            ]
                        )

                    def create():
                        v, ix = primitive(src)
                        return vertices(v, ix, layer, tangent_sign=-1 if src == "box" else 1)

                    parts.append(world.mesh(shape, create))
                else:
                    if src not in doc["assets"]:
                        raise ValueError(f"Unknown asset {src} on {key}")
                    path = asset_path(root, src)
                    data = read(inside(path, "asset.json"))
                    if not data["meshes"]:
                        raise ValueError(f"No meshes in {src}")
                    if layer is None:
                        start = surfaces(("asset", src), path, data, a)
                    for j, mesh in enumerate(data["meshes"]):
                        with np.load(inside(path, mesh["file"]), allow_pickle=False) as arr:
                            v = np.asarray(arr["v"], dtype="<f4")
                            ix = np.asarray(arr["ix"])
                        if (
                            v.ndim != 2
                            or v.shape[1] != 12
                            or not 3 <= len(v) <= 1_000_000
                            or not np.all(np.isfinite(v))
                            or np.max(np.abs(v[:, :3])) > 1e6
                            or ix.dtype.kind not in "ui"
                            or ix.size % 3
                            or not 3 <= ix.size <= 6_000_000
                            or ix.min() < 0
                            or ix.max() >= len(v)
                        ):
                            raise ValueError(f"Invalid vertices or indices in {src} mesh {j}")
                        if layer is None:
                            if (
                                v[:, 11].min() < 32
                                or v[:, 11].max() >= 32 + len(data["materials"])
                                or np.any(v[:, 11] % 1)
                            ):
                                raise ValueError(f"Bad material index in {src} mesh {j}")
                            v[:, 11] += start
                        else:
                            v[:, 11] = 32 + layer
                        if a.get("mirror_x"):
                            v, ix = mirror_x(v, ix)
                        parts.append(world.mesh((shape, j), lambda: (v, ix.reshape(-1, 3))))
                cache[shape] = parts
            parts = cache[shape]
        if len(parts) > 1 and (a.get("action", "still") != "still" or a.get("body") == "dynamic"):
            raise ValueError(f"{key} needs a single mesh for gameplay actions or dynamic bodies")
        for model, v, ix in parts:
            row = actor(
                len(world.items) + 1,
                model,
                pos,
                rot,
                size,
                color,
                energy=a.get("glow", 30 if model == 15 else 0),
                radius=a.get("range", 6 if model == 15 else 1),
            )
            slot = int(v[0, 11]) - 32 if v is not None else -1
            if slot in glass:
                surface = pack["materials"][slot]
                tint = np.multiply(surface[:3], color)
                row[2] = int(row[2]) | 1028  # Transmissive pane, no opaque shadow.
                row[12:15] = np.where(tint <= .0031308, 12.92*tint, 1.055*tint**(1/2.4)-.055)
                row[15:19] = [surface[5], *glass[slot], -1]
                row[27] = np.clip(np.min(np.ptp(v[:, :3], axis=0)*size)*1000, .05, 500)
            row[19] = BODIES.index(a.get("body", "ghost"))
            row[22] = 0.6
            row[23] = ACTIONS.index(a.get("action", "still"))
            row[24] = a.get("speed", 1)
            row[25] = a.get("amplitude", 1)
            if "light" in a:
                from .unreal_shot import flags

                row[2] = flags(a)
                pack.setdefault("lightShapes", {})[a["light"]["shape"]] = True
            world.items.append(row)
            if v is not None:
                points.extend(bounds((v[:, :3] * size) @ basis.T + pos))
                total += ix.size // 3
        metadata.append(
            dict(
                name=key,
                asset=src,
                first=first,
                count=len(parts),
                triangles=total,
                bounds=bounds(np.array(points)) if points else [pos.tolist()] * 2,
                background=bool(a.get("background", False)),
            )
        )
    cloth = []
    if doc.get("chaos", {}).get("cloth"):
        from .chaos_cloth import cook as cook_cloth

        cloth = cook_cloth(doc["chaos"]["cloth"], world, pack, metadata)
    if not pack["materials"] or len(pack["materials"]) > 1024:
        raise ValueError("A scene needs geometry and at most 1,024 materials")
    if len(world.items) > 4096 or len(world.meshes) > 256:
        raise ValueError("Scene exceeds 4,096 actors or 256 meshes")
    if sum(a[1] == 15 for a in world.items) > 32:
        raise ValueError("Scene exceeds 32 active local lights")
    primary = [m["bounds"] for m in metadata if m["triangles"] and not m["background"]]
    area = bounds(np.array(primary).reshape(-1, 3)) if primary else [[-2, 0, -2], [2, 2, 2]]
    center = np.mean(area, axis=0)
    span = max(0.4, np.linalg.norm(np.subtract(*area)))
    cfg = doc.get("camera", {})
    aim = vector(cfg.get("target", center.tolist()))
    eye = vector(
        cfg.get(
            "position", (center + normalize(np.array([0.58, 0.36, 0.95])) * span * 1.22).tolist()
        )
    )
    forward = np.subtract(aim, eye)
    if np.linalg.norm(forward) < 0.001:
        raise ValueError("Camera position and target must differ")
    world.cameras = [camera(eye, forward, number(cfg.get("fov", 44), 15, 110, "fov"))]
    for layer in pack["layers"]:
        for path in layer.values():
            with Image.open(path) as image:
                if image.width != image.height or image.width > 4096:
                    raise ValueError(f"Expected a square texture up to 4096 pixels in {path}")
                maximum = max(maximum, image.width)
    if maximum * maximum * len(pack["layers"]) > 32 * 1024**2:
        raise ValueError(
            "Texture array exceeds 32 megapixels per channel group. Reduce texture sizes."
        )
    for i, layer in enumerate(pack["layers"]):
        for c, path in layer.items():
            label = f"layer-{i}-{c}.webp"
            with Image.open(path) as im:
                if im.width != maximum or im.format != "WEBP":
                    planes = [
                        channel.resize((maximum, maximum), Image.Resampling.LANCZOS)
                        for channel in im.convert("RGBA").split()
                    ]
                    Image.merge("RGBA", planes).save(dest / label, lossless=True, exact=True)
                else:
                    (dest / label).write_bytes(path.read_bytes())
            layer[c] = label
    scene = dict(title=doc["title"], bounds=area, actors=metadata, camera=world.cameras[0], target=aim)
    if glass:
        scene["transmission"] = True
    if doc.get("projectors"):
        from .unreal_decals import assemble_projectors

        assemble_projectors(root, doc["projectors"], metadata, pack, dest)
    if "chaos" in doc or any("physics" in a for a in doc["actors"]):
        from .chaos import cook

        profile = cook(doc, world, metadata[:len(doc["actors"])])
        if cloth:
            if "ocean" in doc.get("unreal", {}):
                raise ValueError("OceanResearch uses its own boat simulation")
            profile = profile or {"bodies": [], "joints": []}
            profile["cloth"] = cloth
            world.settings[24] = number(doc["chaos"].get("gravity", 9.8), -1000, 1000, "gravity")
        if profile:
            scene["chaos"] = profile
    if "character" in doc:
        from .chaos_character import cook as cook_character

        scene["character"] = cook_character(doc["character"], world)
    if "gameplay" in doc:
        from .unreal_flow import Flow
        from .unreal_gameplay import cook as cook_gameplay

        scene["gameplay"] = cook_gameplay(doc)
        if "gameplay_variables" in doc:
            scene["gameplay_variables"] = Flow(doc["gameplay_variables"]).variables
    return world, pack, scene
