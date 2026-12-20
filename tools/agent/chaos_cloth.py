"""Cook world-space Unreal cloth particles as two-sided, deformable SCWORLD meshes."""

from collections import Counter

import numpy as np

from tools.surface_cook import actor

from .chaos import xyz
from .project import number, vector


def geometry(panel, layer):
    points = panel["positions"]
    indices = panel["indices"]
    pins = panel["pins"]
    if not isinstance(points, list) or not 3 <= len(points) <= 16384:
        raise ValueError("A cloth surface requires 3 to 16384 particles")
    count = len(points)
    if (
        not isinstance(indices, list)
        or not 3 <= len(indices) <= 98304
        or len(indices) % 3
    ):
        raise ValueError("Expected 1 to 32768 cloth triangles")
    if (
        not isinstance(pins, list)
        or len(pins) > count
        or any(type(i) is not int or not 0 <= i < count for i in indices + pins)
        or len(set(pins)) != len(pins)
    ):
        raise ValueError("Invalid cloth indices or pins")
    if len(set(indices)) != count:
        raise ValueError("Unused cloth particles")
    p = np.asarray(
        [vector(v, -1e6, 1e6, "cloth position") for v in points], dtype="<f4"
    )
    ix = np.asarray(indices, dtype="<u4").reshape(-1, 3)
    faces = set()
    edges = Counter()
    for i, j, k in ix.tolist():
        face = tuple(sorted((i, j, k)))
        if face in faces:
            raise ValueError("Duplicate cloth face")
        faces.add(face)
        for a, b in ((i, j), (j, k), (k, i)):
            edges[min(a, b), max(a, b)] += 1
    if max(edges.values()) > 2:
        raise ValueError("Non-manifold cloth surface")
    a, b, c = p[ix].transpose(1, 0, 2)
    face_normals = np.cross(b - a, c - a)
    if (
        np.min(np.linalg.norm(face_normals, axis=1)) < 1e-12
        or min(
            np.min(np.linalg.norm(u - v, axis=1)) for u, v in ((a, b), (b, c), (a, c))
        )
        < 1e-6
    ):
        raise ValueError("Collapsed cloth triangle")
    normals = np.zeros_like(p)
    for column in ix.T:
        np.add.at(normals, column, face_normals)
    scale = np.linalg.norm(normals, axis=1, keepdims=True)
    normals /= np.maximum(1e-10, scale)
    normals[scale[:, 0] < 1e-10] = [0, 1, 0]
    v = np.zeros((2 * count, 12), dtype="<f4")
    v[:count, :3] = v[count:, :3] = p
    v[:count, 3:6] = normals
    v[count:, 3:6] = -normals
    v[:, 10:] = [4, 32 + layer]
    return v, np.concatenate([ix, count + ix[:, ::-1]])


def attach(data, doc, rows, issues, skipped, used, unique):
    raw = data["cloth"]
    if not isinstance(raw, list) or len(raw) > 64:
        raise ValueError("Expected up to 64 cloth panels")
    panels = []
    count = faces = 0
    for desc in raw:
        try:
            if not isinstance(desc, dict) or not isinstance(
                desc.get("positions"), list
            ):
                raise ValueError("Expected an object with cloth positions")
            key = unique(desc["name"], used)
            panel = dict(
                name=key,
                positions=[xyz(p, 0.01) for p in desc["positions"]],
                indices=desc["indices"],
                pins=desc["pins"],
                wind=[0, 0, 0],
                color=[0.025, 0.42, 0.78],
            )
            v, ix = geometry(panel, 0)
        except (ValueError, TypeError, KeyError) as error:
            skipped["Invalid cloth panel"] += 1
            issues.append(f"Skipped cloth panel. {error}")
            continue
        panels.append(panel)
        faces += len(ix)
        count += len(panel["positions"])
        rows.append(
            dict(
                name=key,
                label=desc.get("label", key),
                cls="ChaosCloth",
                at=v[:, :3].mean(axis=0).tolist(),
                asset="cloth",
                source=desc["name"],
            )
        )
    if not panels:
        return {}
    g = number(data.get("gravity_z", -980), -1e5, 1e5, "gravity_z") * -0.01
    doc.setdefault("chaos", dict(joints=[], gravity=g))["cloth"] = panels
    issues.append(
        "Cloth uses the two-sided LOD 0 simulation surface, default fabric and world pins. Check rest poses, material, bone motion and painted limits."
    )
    return dict(cloth_panels=len(panels), cloth_particles=count, cloth_triangles=faces)


def cook(panels, world, pack, metadata):
    if not isinstance(panels, list) or len(panels) > 64:
        raise ValueError("Expected up to 64 cloth panels")
    rows = []
    names = {m["name"] for m in metadata}
    for panel in panels:
        name = panel["name"]
        if not isinstance(name, str) or not name or name in names:
            raise ValueError("Cloth panels must have unique names")
        names.add(name)
        layer = len(pack["materials"])
        pack["materials"].append(
            [
                *vector(panel["color"], 0, 1, "cloth color"),
                -1,
                1,
                0.78,
                0,
                0,
                0,
                0,
                1,
                1,
            ]
        )
        kind, v, ix = world.mesh(
            ("cloth", name), lambda panel=panel, layer=layer: geometry(panel, layer)
        )
        first = len(world.items)
        world.items.append(actor(first + 1, kind, [0, 0, 0]))
        metadata.append(
            dict(
                name=name,
                asset="cloth",
                first=first,
                count=1,
                triangles=len(ix),
                bounds=[v[:, :3].min(axis=0).tolist(), v[:, :3].max(axis=0).tolist()],
                background=False,
            )
        )
        count = len(panel["positions"])
        rows.append(
            [
                name,
                kind,
                layer,
                count,
                len(panel["indices"]),
                len(panel["pins"]),
                *vector(panel.get("wind", [0, 0, 0]), -1000, 1000, "wind acceleration"),
                *v[:count, :3].reshape(-1).tolist(),
                *panel["indices"],
                *panel["pins"],
            ]
        )
    return rows
