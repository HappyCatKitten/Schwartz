"""Segment a simulated skeletal mesh into rigid pieces in the editor commandlet."""

import hashlib
import json
import math
import runpy
from collections import Counter
from pathlib import Path

# Reuse the UE-local GLB writer and its coordinate conversion. No third-party
# Python packages are needed in the editor interpreter.
geometry = runpy.run_path(str(Path(__file__).with_name("unreal_fracture.py")))
rotate = geometry["rotate"]


def local_vertex(body, vertex):
    q = body["q"]
    inverse = [-q[0], -q[1], -q[2], q[3]]
    relative = [vertex[k] - body["p"][k] for k in range(3)]
    p = rotate(inverse, relative)
    n = rotate(inverse, vertex[3:6])
    scale = body["s"]
    return (
        [p[k] / scale[k] for k in range(3)]
        + [n[k] * scale[k] for k in range(3)]
        + vertex[6:8]
    )


def segment(raw):
    """Use summed corner weights to keep every face intact and assigned once."""
    bodies = raw["bodies"]
    if not 1 <= len(bodies) <= 256:
        raise ValueError("Expected 1 to 256 skeletal bodies")
    for body in bodies:
        if any(not math.isfinite(s) or abs(s) < 1e-6 for s in body["s"]):
            raise ValueError("Zero or non-finite skeletal bone scale")
    parts = [{"vertices": [], "faces": []} for _ in bodies]
    unweighted = 0
    for section in raw.get("sections", []):
        slot = section["slot"]
        vertices = section["vertices"]
        indices = section["indices"]
        if len(indices) % 3 or any(not 0 <= i < len(vertices) for i in indices):
            raise ValueError("Malformed skeletal triangle indices")
        remap = {}
        for start in range(0, len(indices), 3):
            triangle = indices[start : start + 3]
            if len(set(triangle)) != 3:
                continue
            weights = Counter()
            for index in triangle:
                v = vertices[index]
                if len(v) < 8 or len(v) % 2:
                    raise ValueError("Malformed skeletal vertex")
                for k in range(8, len(v), 2):
                    if not 0 <= v[k] < len(bodies):
                        raise ValueError("Missing skeletal body")
                    weights[v[k]] += v[k + 1]
            if weights:
                owner = max(weights, key=weights.get)
            else:
                center = [sum(vertices[i][j] for i in triangle) / 3 for j in range(3)]
                owner = min(
                    range(len(bodies)), key=lambda b: math.dist(center, bodies[b]["p"])
                )
                unweighted += 1
            piece = parts[owner]
            face = []
            for index in triangle:
                pair = owner, index
                if pair not in remap:
                    remap[pair] = len(piece["vertices"])
                    piece["vertices"].append(
                        local_vertex(bodies[owner], vertices[index])
                    )
                face.append(remap[pair])
            piece["faces"].append(face + [slot])
    return parts, unweighted


def physics(body):
    shape = body["shape"]
    half = body["half"]
    if shape not in ("capsule", "sphere", "box") or min(half) < 0:
        raise ValueError("Invalid Physics Asset primitive")
    out = {
        "shape": shape,
        "collision": True,
        "gravity": body["gravity"],
        "simulate": body["simulate"],
        "linear_damping": body["linear_damping"],
        "angular_damping": body["angular_damping"],
    }
    for key in ("friction", "restitution"):
        if key in body:
            out[key] = body[key]
    if body["mass_kg"] > 0:
        out["mass_kg"] = body["mass_kg"]
    if shape == "box":
        out["half"] = half
    else:
        out["radius"] = half[0]
        if shape == "capsule":
            out["half_length"] = half[2]
    if body["bounds"]:
        out["approximation"] = (
            "Compound or complex skeletal collider uses local bounds."
        )
    return out


def constraints(raw, rows, prefix, warnings):
    joints = []
    for index, src in enumerate(raw["joints"]):
        a, b = rows[src["a"]], rows[src["b"]]
        if not (a["physics"]["simulate"] or b["physics"]["simulate"]):
            continue
        if src["translated"]:
            warnings.add(
                f"{prefix} has skeletal joints with free or limited translation. Their attachment positions are locked."
            )
        joint = {
            "name": f"{prefix}.joint.{index}",
            "a": a["name"],
            "b": b["name"],
            "p": src["p"],
            "kind": "ball" if any(src["angular_limits"]) else "weld",
            "disable_collision": src["disable_collision"],
        }
        if joint["kind"] == "ball":
            for key in ("angular_limits", "frame_x", "frame_y"):
                joint[key] = src[key]
        for key in ("break_force", "break_torque"):
            if key in src:
                joint[key] = src[key]
        joints.append(joint)
    return joints


def emit(raw, actor, comp, scene, patch_glb, data, call, warnings):
    parts, orphaned = segment(raw)
    prefix = f"{actor.get_name()}.{comp.get_name()}"
    source = raw["source"]
    has_surface = any(p["faces"] for p in parts)
    rows, meshes, proxies = [], {}, 0
    for index, (body, piece) in enumerate(zip(raw["bodies"], parts)):
        if not piece["faces"]:
            # A node without faces still carries collision and joint endpoints.
            half = list(body["half"])
            if body["shape"] == "capsule":
                half[2] += half[0]
            if has_surface:
                # The runtime needs one render slot per bound collider. Keep
                # unweighted nodes at 1 mm without scaling their physics.
                half = [0.05, 0.05, 0.05]
            piece["vertices"], piece["faces"] = geometry["box"](
                [-v for v in half], half
            )
            proxies += 1
        payload, slots = geometry["glb"](piece)
        materials = [call(comp, "get_material", i) if i >= 0 else None for i in slots]
        paths = [m.get_path_name() if m else None for m in materials]
        token = hashlib.sha256(payload + json.dumps(paths).encode()).hexdigest()[:24]
        key = source + "#" + token
        if key not in data["meshes"] and key not in meshes:
            path = scene.folder / "glb" / f"skeletal_{token}.glb"
            path.write_bytes(payload)
            count = patch_glb(
                path, [scene.materials.convert(m) for m in materials], warnings
            )
            meshes[key] = {
                "file": path.relative_to(scene.folder).as_posix(),
                "name": "bone_" + token,
                "source": source,
                "triangles": count,
                "materials": paths,
                "slots": list(map(str, slots)),
                "bounds": geometry["bounds"](piece["vertices"]),
            }
        rows.append(
            {
                "name": f"{prefix}.body.{index}",
                "label": f"{actor.get_actor_label()}-{body['bone']}",
                "actor": actor.get_name(),
                "actor_cls": actor.get_class().get_name(),
                "component": comp.get_name(),
                "visible": True,
                "cls": "StaticMeshActor",
                "settings": {},
                "mesh": key,
                "p": body["p"],
                "q": body["q"],
                "s": body["s"],
                "forward": rotate(body["q"], [1, 0, 0]),
                "up": rotate(body["q"], [0, 0, 1]),
                "bone": body["bone"],
                "physics": physics(body),
            }
        )
    joints = constraints(raw, rows, prefix, warnings)
    excluded = [[rows[a]["name"], rows[b]["name"]] for a, b in raw["excluded"]]
    if len(joints) + len(data["constraints"]) > 4096:
        raise ValueError("More than 4096 joints in the exported scene")
    data["actors"].extend(rows)
    data["meshes"].update(meshes)
    data["constraints"].extend(joints)
    data.setdefault("excluded_pairs", []).extend(excluded)
    data.setdefault("ragdolls", []).append(
        {
            "name": prefix,
            "source": source,
            "bodies": len(rows),
            "joints": len(joints),
            "proxy_parts": proxies,
            "excluded_pairs": len(excluded),
        }
    )
    for row in rows:
        scene.physics_components[row["name"]] = comp
    data["materials"].update({k: v for k, v in scene.materials.cache.items() if k})
    warnings.update(scene.warnings)
    warnings.add(
        f"{prefix} uses segmented LOD 0 geometry with rigid bone motion. Seams may open at joints. Skeletal animation, cloth weights and powered drives are omitted."
    )
    if proxies:
        kind = "a 1 mm render marker" if has_surface else "a box visual"
        warnings.add(
            f"{prefix} uses {kind} for each body without assigned triangles ({proxies} total)."
        )
    if orphaned:
        warnings.add(
            f"{prefix} assigned {orphaned} unweighted triangles to the nearest body."
        )


def collect(ue, actor, parts, scene, patch_glb, data, prop, call, warnings):
    cls = getattr(ue, "SkeletalMeshComponent", None)
    if not cls or not scene or prop(actor, "hidden", False):
        return False
    bridge = getattr(ue, "SchwartzRagdollLibrary", None)
    converted = False
    for comp in parts:
        if (
            not isinstance(comp, cls)
            or prop(comp, "is_editor_only")
            or prop(comp, "hidden_in_game")
            or not prop(comp, "visible", True)
        ):
            continue
        if bridge is None:
            if prop(prop(comp, "body_instance"), "simulate_physics", False):
                warnings.add(
                    "Enable --physics-bridges to read simulated skeletal Physics Assets."
                )
            continue
        try:
            text = bridge.read_ragdoll(comp)
            if not text:
                continue
            raw = json.loads(text)
            if raw.get("error"):
                raise ValueError(raw["error"])
            collision = (
                str(call(comp, "get_collision_enabled")).replace("_", "").lower()
            )
            if any(
                k in collision
                for k in ("nocollision", "queryonly", "probeonly", "queryandprobe")
            ):
                warnings.add(
                    f"Skipped {comp.get_name()} with disabled physics collision."
                )
                continue
            emit(raw, actor, comp, scene, patch_glb, data, call, warnings)
            converted = True
        except Exception as error:  # noqa: BLE001 - individual UE component failures stay local.
            warnings.add(f"Skipped skeletal physics on {comp.get_name()}. {error}")
    return converted
