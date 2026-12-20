"""Geometry Collection adapter for the editor commandlet. Uses only Python's stdlib."""

import hashlib
import json
import math
import struct
from collections import defaultdict


def bounds(vertices):
    dimensions = [list(axis) for axis in zip(*(v[:3] for v in vertices))]
    lo = [min(d) for d in dimensions]
    hi = [max(d) for d in dimensions]
    return (
        [(a + b) * 0.5 for a, b in zip(lo, hi)],
        [max(0.01, (b - a) * 0.5) for a, b in zip(lo, hi)],
    )


def glb(piece):
    """Emit one shard as a static mesh. Axis mapping matches Schwartz's UE importer."""
    vertices = piece["vertices"]
    points = [[x * 0.01, z * 0.01, y * 0.01] for x, y, z, *_ in vertices]
    if not all(math.isfinite(f) for v in vertices for f in v):
        raise ValueError("Nonfinite shard vertex")
    groups = defaultdict(list)
    for a, b, c, slot in piece["faces"]:
        if min(a, b, c) < 0 or max(a, b, c) >= len(points):
            raise ValueError("Triangle crosses shard bounds")
        if len({a, b, c}) != 3:
            continue
        groups[slot].extend((a, b, c))
    if not groups:
        raise ValueError("No visible triangles")
    blob = bytearray()
    accessors = []
    views = []

    def stream(rows, width, scalar=False):
        start = len(blob)
        pack = struct.Struct("<I" if scalar else "<" + "f" * width).pack
        for row in rows:
            blob.extend(pack(row) if scalar else pack(*row))
        desc = {
            "bufferView": len(views),
            "componentType": 5125 if scalar else 5126,
            "count": len(rows),
            "type": "SCALAR" if scalar else f"VEC{width}",
        }
        views.append(
            {"buffer": 0, "byteLength": len(blob) - start, "byteOffset": start}
        )
        if rows is points:
            desc.update(min=list(map(min, zip(*rows))), max=list(map(max, zip(*rows))))
        accessors.append(desc)
        return len(accessors) - 1

    attrs = {"POSITION": stream(points, 3)}
    if all(len(v) >= 6 and math.hypot(*v[3:6]) > 1e-8 for v in vertices):
        normals = [[v[i] / math.hypot(*v[3:6]) for i in (3, 5, 4)] for v in vertices]
        attrs["NORMAL"] = stream(normals, 3)
        # Some custom collections were generated with the opposite winding.
        for indices in groups.values():
            for k in range(0, len(indices), 3):
                a, b, c = indices[k : k + 3]
                u = [x - y for x, y in zip(points[b], points[a])]
                v = [x - y for x, y in zip(points[c], points[a])]
                normal = [sum(normals[i][j] for i in (a, b, c)) for j in range(3)]
                if (
                    sum(
                        (u[j - 2] * v[j - 1] - v[j - 2] * u[j - 1]) * normal[j]
                        for j in range(3)
                    )
                    < 0
                ):
                    indices[k + 1], indices[k + 2] = c, b
    if all(len(v) >= 8 for v in vertices):
        attrs["TEXCOORD_0"] = stream([v[6:8] for v in vertices], 2)
    slots = sorted(groups)
    primitives = [
        {"attributes": attrs, "indices": stream(groups[s], 1, True)} for s in slots
    ]
    doc = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": primitives}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    }
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    header += b" " * (-len(header) % 4)
    start = struct.pack(
        "<4sIII4s", b"glTF", 2, 28 + len(header) + len(blob), len(header), b"JSON"
    )
    return start + header + struct.pack("<I4s", len(blob), b"BIN\0") + blob, slots


def rotate(q, point):
    """Rotate a vector by a UE xyzw quaternion."""
    # q also has a scalar fourth component, so wrap only its three vector indices.
    x, y, z, w = q
    v = [x, y, z]
    t = [2 * (v[j - 2] * point[j - 1] - v[j - 1] * point[j - 2]) for j in range(3)]
    return [
        point[j] + w * t[j] + v[j - 2] * t[j - 1] - v[j - 1] * t[j - 2]
        for j in range(3)
    ]


def hierarchy(parents, bone):
    path = []
    while 0 <= bone < len(parents):
        if bone in path:
            raise ValueError("Cycle in collection bone parents")
        path.append(bone)
        bone = parents[bone]
    return path


def bonds(raw, centers):
    """Map graph edges to leaves, or infer a spanning tree per connected cluster."""
    groups = defaultdict(list)
    paths = {}
    for bone in sorted(centers):
        paths[bone] = hierarchy(raw.get("parents", []), bone) or [bone]
        for parent in paths[bone]:
            groups[parent].append(bone)

    def closest(aa, bb):
        return min(
            (math.dist(centers[a], centers[b]), a, b) for a in aa for b in bb if a != b
        )

    pairs = set()
    for a, b in raw.get("edges", []):
        if groups[a] and groups[b] and a != b:
            _, i, j = closest(groups[a], groups[b])
            pairs.add(tuple(sorted((i, j))))
    inferred = not pairs
    if inferred:
        # Connect children within each hierarchy level before connecting sibling clusters.
        # Distinct unparented roots are independent. Proxies lack that information.
        if not raw.get("parents"):
            groups[-1] = sorted(centers)
        for parent, items in groups.items():
            children = defaultdict(list)
            for i in items:
                path = paths[i]
                if parent != i:
                    child = path[path.index(parent) - 1] if parent != -1 else i
                    children[child].append(i)
            if len(children) < 2:
                continue
            current = children.pop(min(children))
            candidates = {}
            while children:
                for child, leaves in children.items():
                    candidate = closest(current, leaves)
                    if child not in candidates or candidate < candidates[child]:
                        candidates[child] = candidate
                key = min(candidates, key=candidates.get)
                _, a, b = candidates.pop(key)
                current = children.pop(key)
                pairs.add(tuple(sorted((a, b))))
    for a, b in sorted(pairs):
        common = set(paths[a]) & set(paths[b])
        level = max(0, len(common) - 1)
        yield a, b, level, inferred


def box(lo, hi):
    """Local closed box for a named, explicit Python-only approximation."""
    vertices, faces = [], []
    for axis in range(3):
        for side in (-1, 1):
            start = len(vertices)
            for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
                point, normal = [0] * 3, [0] * 3
                normal[axis] = side
                point[axis] = (hi if side > 0 else lo)[axis]
                point[axis - 2] = (lo, hi)[u][axis - 2]
                point[axis - 1] = (lo, hi)[v][axis - 1]
                vertices.append(point + normal + [u, v])
            faces += [
                [start, start + 1, start + 2, 0],
                [start, start + 2, start + 3, 0],
            ]
    return vertices, faces


def proxy(component, call):
    """Use only the editor's rest transforms and mass bounds, never arbitrary shards."""
    transforms = call(component, "get_initial_local_rest_transforms") or []
    if not transforms or len(transforms) > 4096:
        raise ValueError(
            "No accessible rest transforms. Load the SchwartzFracture plugin."
        )
    levels = [
        call(component, "get_initial_level", i) or 0 for i in range(len(transforms))
    ]
    deepest = max(levels)
    pieces = []
    for i, transform in enumerate(transforms):
        if levels[i] != deepest:
            continue
        result = call(component, "get_mass_and_extents", i)
        if not result:
            continue
        mass, extents = result
        lo = [getattr(extents.min, k) for k in "xyz"]
        hi = [getattr(extents.max, k) for k in "xyz"]
        if any(b <= a for a, b in zip(lo, hi)):
            continue
        # UE exposes a mass-frame transform and a geometry-frame AABB here.
        # Recentre the approximate box so a nonzero asset pivot isn't counted twice.
        half = [(b - a) / 2 for a, b in zip(lo, hi)]
        lo, hi = [-x for x in half], half
        world = transform.multiply(component.get_world_transform())
        q = world.rotation
        vertices, faces = box(lo, hi)
        pieces.append(
            {
                "id": i,
                "p": [getattr(world.translation, k) for k in "xyz"],
                "s": [getattr(world.scale3d, k) for k in "xyz"],
                "q": [q.x, q.y, q.z, q.w],
                "mass": mass,
                "vertices": vertices,
                "faces": faces,
            }
        )
    return {"pieces": pieces, "parents": [], "anchors": [], "edges": []}


def export_collection(ue, actor, comp, scene, patch_glb, data, prop, call, warnings):
    if (
        prop(actor, "hidden", False)
        or prop(comp, "hidden_in_game", False)
        or not prop(comp, "visible", True)
        or prop(comp, "is_editor_only", False)
        or prop(comp, "visible_in_scene_capture_only", False)
    ):
        return
    rest = prop(comp, "rest_collection")
    if rest is None:
        raise ValueError("No rest collection assigned")
    lib = getattr(ue, "SchwartzFractureLibrary", None)
    if lib:
        raw = json.loads(lib.read_collection(comp))
        if raw.get("error"):
            raise ValueError(raw["error"])
    else:
        raw = proxy(comp, call)
    pieces = [p for p in raw["pieces"] if p["faces"]]
    if not pieces:
        raise ValueError(
            "No usable rigid shards. Check the asset and load SchwartzFracture."
        )
    if len(pieces) > 512:
        raise ValueError("Split the collection into sets of at most 512 visible pieces")
    actor_name = actor.get_name()
    source = rest.get_path_name()
    name = f"{actor_name}.{comp.get_name()}"
    if not lib:
        warnings.add(
            f"{name} uses deepest-level box proxies only. Authored topology, interior "
            "materials, shallower pieces and anchors require SchwartzFracture."
        )
    thresholds = list(
        prop(comp, "damage_threshold") or prop(rest, "damage_threshold") or []
    )
    thresholds = [max(0.0, min(float(x), 1e25)) for x in thresholds]
    clustering = prop(comp, "enable_clustering", True)
    anchors = set(raw["anchors"])
    state = str(prop(comp, "object_type", "")).lower()
    fixed = any(x in state for x in ("static", "kinematic"))
    # The editor reports is_gravity_enabled() false before simulation starts.
    instance = prop(comp, "body_instance")
    gravity = prop(instance, "enable_gravity", True)
    fixed |= not prop(instance, "simulate_physics", True)
    collision = str(call(comp, "get_collision_enabled")).replace("_", "").lower()
    collides = not any(
        x in collision
        for x in ("nocollision", "queryonly", "probeonly", "queryandprobe")
    )
    centers, rows, models = {}, {}, {}
    for piece in pieces:
        bone = piece["id"]
        payload, slots = glb(piece)
        mats = [
            call(comp, "get_material", slot) if slot >= 0 else None for slot in slots
        ]
        paths = [m.get_path_name() if m else None for m in mats]
        token = hashlib.sha256(
            payload + json.dumps([source, paths]).encode()
        ).hexdigest()[:24]
        key = source + "#" + token
        center, half = bounds(piece["vertices"])
        if key not in scene.meshes and key not in models:
            path = scene.folder / "glb" / ("shard_" + token + ".glb")
            path.write_bytes(payload)
            triangles = patch_glb(
                path, [scene.materials.convert(m) for m in mats], warnings
            )
            models[key] = {
                "file": path.relative_to(scene.folder).as_posix(),
                "name": "shard_" + token,
                "source": source,
                "triangles": triangles,
                "materials": paths,
                "slots": list(map(str, slots)),
                "bounds": [center, half],
            }
        held = fixed or bool(
            anchors.intersection(hierarchy(raw["parents"], bone) or [bone])
        )
        body = {
            "shape": "box",
            "center": center,
            "half": half,
            "simulate": not held,
            "collision": collides,
            "gravity": gravity is not False,
            "approximation": "Shard collisions use local box bounds.",
        }
        if piece.get("mass", 0) > 0:
            body["mass_kg"] = max(0.0001, piece["mass"])
        p, q, scale = piece["p"], piece["q"], piece["s"]
        delta = rotate(q, [x * y for x, y in zip(center, scale)])
        centers[bone] = [x + y for x, y in zip(p, delta)]
        rows[bone] = {
            "name": f"{name}.{bone}",
            "label": f"{actor.get_actor_label()} · piece {bone}",
            "actor": actor_name,
            "actor_cls": actor.get_class().get_name(),
            "component": comp.get_name(),
            "visible": True,
            "settings": {},
            "mesh": key,
            "cls": "StaticMeshActor",
            "p": p,
            "q": q,
            "s": scale,
            "forward": rotate(q, [1, 0, 0]),
            "up": rotate(q, [0, 0, 1]),
            "physics": body,
            "bone": bone,
        }
    joints = []
    inferred = False
    if clustering and collides:
        for i, j, level, inferred in bonds(raw, centers):
            a, b = rows[i], rows[j]
            if not (a["physics"]["simulate"] or b["physics"]["simulate"]):
                continue
            anchor = [(x + y) / 2 for x, y in zip(centers[i], centers[j])]
            threshold = (
                thresholds[min(level, len(thresholds) - 1)] if thresholds else 50000.0
            )
            joints.append(
                {
                    "name": f"{name}.bond.{i}.{j}",
                    "a": a["name"],
                    "b": b["name"],
                    "kind": "weld",
                    "p": anchor,
                    "break_force": threshold,
                    "disable_collision": True,
                }
            )
    if len(joints) + len(data["constraints"]) > 4096:
        raise ValueError("Split the map to stay below the 4096 joint limit")
    warning = f"{name} uses box colliders. Any anchored pieces become fixed bodies."
    if joints:
        warning += (
            " Breakable welds approximate cluster strain (1 strain unit → 0.01 N)."
        )
        if not thresholds:
            warning += " Missing thresholds default to 500 N."
    warnings.add(warning + " Chaos fracture propagation is not replayed.")
    if inferred and joints:
        method = "hierarchy and proximity" if raw["parents"] else "proxy proximity"
        warnings.add(f"{name} has no usable graph. Welds inferred from {method}.")
    data.setdefault("fractures", []).append(
        {
            "name": name,
            "source": source,
            "geometry": "authored" if lib else "box-proxy",
            "parents": raw["parents"],
            "anchors": raw["anchors"],
            "damage_threshold": thresholds,
            "pieces": len(rows),
            "welds": len(joints),
            "inferred_edges": inferred,
        }
    )
    data["actors"].extend(rows.values())
    data["meshes"].update(models)
    data["constraints"].extend(joints)
    data["materials"].update({k: v for k, v in scene.materials.cache.items() if k})
    warnings.update(scene.warnings)
