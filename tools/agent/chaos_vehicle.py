"""Translate authored UE vehicles into Schwartz SI suspension and drive settings."""

import math
from statistics import mean

from .project import asset_path, name, number, validate_actor, vector, write


# Order is part of the browser ABI. See src/constraints/vehicle.rs.
FIELDS = (
    ("track", .05, 100), ("wheelbase", .05, 100), ("mount_y", -25, 25),
    ("radius", .01, 10), ("rest_length", .01, 10),
    ("stiffness", 1, 1e8), ("damping", 0, 1e7), ("grip", 0, 8),
    ("drive_force", 0, 1e8), ("brake_force", 0, 1e8),
    ("max_speed", .1, 1000), ("max_steer", 0, 1.4),
)
CORNERS = ("FL", "FR", "RL", "RR")


def values(spec):
    numbers = [number(spec.get(k), lo, hi, k) for k, lo, hi in FIELDS]
    if math.tan(spec["max_steer"]) * spec["track"] * .5 >= spec["wheelbase"]:
        raise ValueError("Vehicle steering angle exceeds axle geometry")
    return numbers


def cook(doc, metadata):
    """Resolve visual groups after primitive and material splitting."""
    configs = doc.get("chaos", {}).get("vehicles", [])
    if not isinstance(configs, list) or len(configs) > 256:
        raise ValueError("Expected up to 256 vehicles")
    if not configs:
        return []
    actors = {a["name"]: (a, m) for a, m in zip(doc["actors"], metadata, strict=True)}
    used, seen, out = set(), set(), []
    for spec in configs:
        if not isinstance(spec, dict):
            raise ValueError("Expected a vehicle object")
        label, chassis = name(spec.get("name")), name(spec.get("chassis"))
        if label in seen or chassis in used:
            raise ValueError(f"Duplicate vehicle or chassis {label}")
        seen.add(label)
        used.add(chassis)
        if chassis not in actors or not actors[chassis][0].get("physics", {}).get("mass"):
            raise ValueError(f"Vehicle {label} needs a dynamic chassis")
        wheels = spec.get("wheels", [None] * 4)
        if not isinstance(wheels, list) or len(wheels) != 4:
            raise ValueError(f"{label} needs four wheel slots in FL FR RL RR order")
        row = [label, chassis]
        for wheel in wheels:
            if wheel is None:
                row.extend((-1, 0))
                continue
            if name(wheel) not in actors or wheel in used:
                raise ValueError(f"Missing or shared vehicle wheel {wheel}")
            actor, meta = actors[wheel]
            if ("physics" in actor or actor.get("body", "ghost") != "ghost"
                    or actor.get("action", "still") != "still"
                    or actor["asset"] in ("light", "spawn") or meta["count"] < 1):
                raise ValueError(f"Wheel {wheel} must be a passive render mesh")
            used.add(wheel)
            row.extend((meta["first"], meta["count"]))
        out.append(row + values(spec))
    return out


def configure(raw, gravity):
    """Fit one symmetric axle pair to four wheel resting positions in UE cm."""
    if any(abs(s - 1) > 1e-4 for s in vector(raw.get("s", [1, 1, 1]))):
        raise ValueError("Scaled vehicle actors require manual setup")
    wheels = raw.get("wheels")
    if not isinstance(wheels, list) or len(wheels) != 4:
        raise ValueError("Expected four wheels")
    for w in wheels:
        if not isinstance(w, dict):
            raise ValueError("Expected wheel settings")
        vector(w.get("p"), -1e5, 1e5, "wheel centre")
    by_x = sorted(wheels, key=lambda w: -w["p"][0])
    wheels = [w for i in (0, 2) for w in sorted(by_x[i:i+2], key=lambda w: w["p"][1])]
    front, rear = wheels[:2], wheels[2:]
    if (min(w["p"][0] for w in front) <= max(w["p"][0] for w in rear)
            or any(l["p"][1] >= r["p"][1] for l, r in (front, rear))):
        raise ValueError("Cannot identify two distinct vehicle axles")

    def avg(key, default, lo=0, hi=1e5):
        return mean(number(w.get(key, default), lo, hi, key) for w in wheels)

    mass = number(raw.get("mass"), 1, 1e7, "vehicle mass")
    track = mean(r["p"][1] - l["p"][1] for l, r in (front, rear)) * .01
    base = mean(f["p"][0] - r["p"][0] for f, r in zip(front, rear)) * .01
    radius = avg("wheel_radius", None, 1, 1000) * .01
    width = avg("wheel_width", 22, .5, 1000) * .01
    height = number(raw.get("chassis_height", 140), 1, 1e4, "chassis height") * .01
    centre = [mean(w["p"][i] for w in wheels) for i in range(3)]
    pivot = vector(raw.get("pivot", [*centre[:2], centre[2] + height * 20]), -1e5, 1e5, "pivot")
    lift = (pivot[2] - centre[2]) * .01
    # Match the static ride height under a quarter of the sprung mass.
    travel = (avg("suspension_max_raise", 10) + avg("suspension_max_drop", 10)) * .01
    rest = max(.08, travel)
    load = mass * max(gravity, 0) * .25
    stiffness = max(1, avg("spring_rate", 300) * 100, load / (.8 * rest))
    damping = 2 * avg("suspension_damping_ratio", .5) * math.sqrt(stiffness * mass * .25)
    gears = raw.get("gears", [])
    if not isinstance(gears, list) or len(gears) > 64:
        raise ValueError("Expected a list of forward gears")
    ratios = [number(g, .001, 1000, "gear ratio") for g in gears] or [1]
    final = number(raw.get("final_ratio", 1), .001, 1000, "final ratio")
    torque = number(raw.get("max_torque", 0), 0, 1e7, "engine torque")
    efficiency = number(raw.get("efficiency", 1), 0, 1, "efficiency")
    rpm = number(raw.get("max_rpm", 0), 0, 1e7, "max rpm")
    drive = torque * final * max(ratios) * efficiency / radius if torque else mass * 6
    brake = sum(number(w.get("max_brake_torque", 1500), 0, 1e7, "brake torque")
                for w in wheels if w.get("affected_by_brake", True)) / radius
    speed = rpm * math.tau / 60 * radius / (min(ratios) * final) if rpm else 34
    angles = [number(w.get("max_steer_angle", 30), 0, 90, "steering")
              for w in front if w.get("affected_by_steering", True)]
    spec = dict(track=track, wheelbase=base, mount_y=rest - load / stiffness - lift,
                radius=radius, rest_length=rest, stiffness=stiffness, damping=damping,
                grip=min(8, avg("friction_force_multiplier", 1.15)),
                drive_force=drive, brake_force=brake, max_speed=speed,
                max_steer=math.radians(mean(angles)) if angles else 0)
    values(spec)
    width_body = number(raw.get("chassis_width", 180), 1, 1e4, "chassis width") * .01
    half = [max(track, width_body) * .5, min(height * .31, lift + radius * .55),
            base * .5 + radius * 1.6]
    return spec, wheels, pivot, half, width, mass


def repair_materials(root, key, info, missing, issues):
    """Approximate only vehicle slots known to have lost their base colour."""
    finishes = (
        (("tyre", "tire", "rubber"), "rubber", [.012, .014, .017], .77, 0),
        (("glass", "window"), "tinted glass", [.016, .033, .049], .09, .72),
        (("chassis", "chasis", "trim"), "dark trim", [.03, .04, .055], .33, .38),
        (("rim", "wheel", "alloy"), "alloy", [.18, .21, .24], .27, .88),
        (("body", "paint"), "amber paint", [.79, .13, .012], .24, .45),
    )
    changed = False
    for label, slot in zip(info["material_names"], info["materials"]):
        if label not in missing or slot[:3] != [.5, .5, .5]:
            continue
        for tokens, finish, color, roughness, metallic in finishes:
            if any(word in label.casefold() for word in tokens):
                slot[:3] = color
                if slot[5:7] == [.5, 0]:
                    slot[5:7] = [roughness, metallic]
                issues.append(f"{key} / {label} uses approximate {finish}. "
                              "The UE base colour graph could not be exported.")
                changed = True
                break
    if changed:
        write(asset_path(root, key) / "asset.json", info)


def attach(data, doc, rows, issues, skipped, model, used, unique, *, root=None):
    """Create one dynamic body and four independent visual groups per car."""
    import numpy as np
    from tools.surface_cook import degrees, point, rotation
    from .unreal import transform

    records = data.get("vehicles", [])
    if not isinstance(records, list) or len(records) > 256:
        raise ValueError("Expected up to 256 Unreal vehicles")
    if not records:
        return {}
    gravity = number(data.get("gravity_z", -980), -1e5, 1e5, "gravity_z") * -.01
    configs = []
    triangles = instances = 0
    missing = {msg.split(" omitted BASE_COLOR:")[0].rsplit("/", 1)[-1]
               for msg in data.get("warnings", [])
               if isinstance(msg, str) and " omitted BASE_COLOR:" in msg}

    def assign(actor, ref, fallback):
        nonlocal triangles, instances
        if ref and not isinstance(ref, str):
            raise ValueError("Expected a vehicle mesh reference")
        asset = model(ref) if ref else None
        if asset:
            actor["asset"], info = asset
            if root is not None and missing:
                repair_materials(root, actor["asset"], info, missing, issues)
            triangles += info["triangles"]
            instances += len(info["meshes"])
        else:
            actor.update(fallback)
            issues.append(f"{actor['name']} uses a {actor['asset']} proxy. No supported mesh.")
            instances += 1
            triangles += 12 if actor["asset"] == "box" else 192
        validate_actor(actor)

    for raw in records:
        if not isinstance(raw, dict):
            raise ValueError("Expected a vehicle record")
        label = raw.get("label") or raw.get("name")
        spec, wheels, pivot, half, width, mass = configure(raw, gravity)
        body_name = unique(label, used)
        spec.update(name=body_name, chassis=body_name, wheels=[])
        origin = point(vector(raw.get("p"), -1e6, 1e6))
        attitude = rotation(raw.get("q", [0, 0, 0, 1]))
        basis = attitude @ np.array([[0, 0, -1], [0, 1, 0], [1, 0, 0]])
        position = origin + attitude @ point(pivot)
        body = dict(name=body_name, at=position.tolist(), rotation=degrees(basis).tolist())
        assign(body, raw.get("mesh"), dict(asset="box", scale=[2*x for x in half],
                                            color=[.95, .29, .08], metallic=.5))
        body["physics"] = dict(shape="box", mass=mass, friction=.7, restitution=.05,
                               half=half if body["asset"] != "box" else [.5] * 3,
                               approximation="Vehicle chassis box", angular_damping=.1)
        actors = [body]
        for corner, w in zip(CORNERS, wheels):
            key = unique(body_name[:60] + "-" + corner, used)
            spec["wheels"].append(key)
            vis = w.get("visual", {})
            if not isinstance(vis, dict):
                raise ValueError("Expected a wheel visual object")
            at = origin + attitude @ point(w["p"])
            wheel = transform(dict(vis, p=[0, 0, 0])) if vis.get("mesh") else {}
            wheel.update(name=key, at=at.tolist())
            diameter = 2 * spec["radius"]
            axle = basis @ np.array([[0, -1, 0], [1, 0, 0], [0, 0, 1]])
            assign(wheel, vis.get("mesh"), dict(asset="cylinder", color=[.1, .1, .11],
                                                 rotation=degrees(axle).tolist(),
                                                 scale=[diameter, width, diameter]))
            actors.append(wheel)
        for obj in actors:
            doc["actors"].append(obj)
            row = dict(name=obj["name"], label=label, cls=raw.get("cls", "WheeledVehiclePawn"),
                       asset=obj["asset"], at=obj["at"], source=raw.get("name", label))
            if obj is body:
                row["physics"] = body["physics"]
            rows.append(row)
        configs.append(spec)
    doc.setdefault("chaos", dict(gravity=gravity, joints=[]))["vehicles"] = configs
    issues.append("Four-wheel Schwartz suspension and drive approximate Chaos Vehicles. "
                  "Chassis collision uses a box. Blueprint code and gearing curves are omitted.")
    return dict(vehicles=len(configs), vehicle_triangles=triangles, vehicle_instances=instances)
