"""Translate authored Unreal rigid bodies and constraints into the Rust game world.

The editable project uses metres, kilograms and seconds. Collision primitives
stay local to a mesh until the final cook so resizing a placement also resizes
its collider. Joint anchors use world space. A null endpoint means world.
"""

import math
from collections import Counter

from .project import number, vector

SHAPES = {"box": 1, "sphere": 2, "capsule": 3}
JOINTS = {"weld": 1, "ball": 2, "hinge": 3, "slider": 4}
ZERO = [0, 0, 0]


def flag(obj, key, default=False):
    value = obj.get(key, default)
    if type(value) is not bool:
        raise ValueError(f"{key} must be true or false")
    return value


def xyz(v, factor):
    # The cooker swaps Y and Z. Axial vectors (angular velocity) also
    # change sign because the coordinate change is a reflection.
    x, y, z = vector(v, -1e8, 1e8)
    return [x * factor, z * factor, y * factor]


def import_body(raw, name, issues, counts):
    if not isinstance(raw, dict):
        raise TypeError(f"{name} needs a physics object")
    if not flag(raw, "collision", True):
        counts["disabled"] += 1
        return None
    shape = raw.get("shape")
    if shape not in SHAPES:
        raise ValueError(f"Unknown shape {shape}")
    body = {"shape": shape, "center": xyz(raw.get("center", ZERO), 0.01)}
    if shape in ("sphere", "capsule"):
        if shape == "capsule":
            body["half_length"] = number(raw.get("half_length"), 0, 1e8, "half length") * 0.01
        body["radius"] = number(raw.get("radius"), 0.0001, 1e8, "radius") * 0.01
    else:
        body["half"] = xyz(raw.get("half"), 0.01)
    dynamic = flag(raw, "simulate")
    mass = raw.get("mass_kg")
    if dynamic and mass is None:
        issues.append(f"{name} had no measured physics mass. Assigned 1 kg.")
        mass = 1
    body.update(
        mass=mass if dynamic else 0,
        gravity=flag(raw, "gravity", True),
        friction=raw.get("friction", 0.7),
        restitution=raw.get("restitution", 0.3),
        linear_damping=raw.get("linear_damping", 0.01),
        angular_damping=raw.get("angular_damping", 0),
    )
    if dynamic:
        number(mass, 0.0001, 1e9, "dynamic mass")
        if "velocity" in raw:
            body["velocity"] = xyz(raw["velocity"], 0.01)
        if "angular_velocity" in raw:
            body["angular_velocity"] = xyz(raw["angular_velocity"], -1)
    for field in ("ignore_radial_force", "ignore_radial_impulse"):
        if flag(raw, field):
            body[field] = True
    if raw.get("approximation"):
        body["approximation"] = str(raw["approximation"])
    return body


def import_joint(raw, names, bodies):
    if not isinstance(raw, dict):
        raise TypeError("Invalid joint description")
    joint = {
        "name": raw.get("name"),
        "kind": raw.get("kind"),
        "anchor": xyz(raw.get("p"), 0.01),
        "axis": xyz(raw.get("axis", [1, 0, 0]), 1),
        "disable_collision": flag(raw, "disable_collision"),
    }
    if "travel" in raw:
        joint["travel"] = number(raw["travel"], 0.0001, 1e8, "slider travel") * 0.01
    for side in ("a", "b"):
        if side not in raw or (raw[side] is not None and raw[side] not in names):
            raise ValueError(f"Endpoint {side} has no imported collision body")
        joint[side] = names.get(raw[side])
    # Force in kg cm/s², torque in kg cm²/s². Store N and N·m.
    for field, scale in (("break_force", 0.01), ("break_torque", 0.0001)):
        if field in raw:
            joint[field] = number(raw[field], 0, 1e25, field) * scale
    if "angular_limits" in raw:
        joint["angular_limits"] = raw["angular_limits"]
        for key in ("frame_x", "frame_y"):
            joint[key] = xyz(raw.get(key), 1)
        limit_row(joint)
    if "twist_motor" in raw:
        drive = raw["twist_motor"]
        if not isinstance(drive, dict):
            raise TypeError("Expected a twist motor object")
        acceleration = flag(drive, "acceleration", True)
        # UE 5.9 uses the default angular drive damping scale of 1.5.
        # In force mode both values include cm². Acceleration mode uses
        # angular units and the solver supplies the effective inertia.
        scale = 1 if acceleration else 0.0001
        cap = number(drive.get("max_force", 0), 0, 3.403e38, "drive limit")
        joint["twist_motor"] = {
            "target": -math.tau * number(drive.get("target_rps"), -1e5, 1e5, "rev/s"),
            "damping": 1.5 * scale * number(drive.get("damping"), 0, 1e19, "drive damping"),
            "limit": 0 if cap >= 3.40282e38 else scale * cap,
            "acceleration": acceleration,
        }
        motor_row(joint)
    joint_row(joint, bodies)
    return joint


def attach(data, mapped, doc, rows, issues, skipped):
    """Match exact source component names only. Never infer a world attachment."""
    if "ocean" in data:
        return {}
    counts = Counter()
    names, bodies, duplicates = {}, {}, set()
    for (row, actor), report in zip(mapped, rows, strict=True):
        if "physics" not in row or not row.get("mesh"):
            continue
        source, key = row["name"], actor["name"]
        if source in names:
            duplicates.add(source)
        try:
            body = import_body(row["physics"], key, issues, counts)
            if body is None:
                continue
            body_values(actor, body)
        except (ValueError, TypeError) as error:
            issues.append(f"Skipped physics on {key}. {error}")
            skipped["Invalid collision body"] += 1
            continue
        names[source] = key
        bodies[key] = actor["physics"] = body
        report["physics"] = body
        counts["dynamic" if body["mass"] else "fixed"] += 1
        if "approximation" in body:
            counts["approximations"] += 1
    for name in duplicates:
        del names[name]
    constraints = data.get("constraints", [])
    if not isinstance(constraints, list) or len(constraints) > 4096:
        raise ValueError("Expected up to 4,096 Unreal constraints")
    joints, seen = [], set()
    for i, raw in enumerate(constraints):
        try:
            joint = import_joint(raw, names, bodies)
            if joint["name"] in seen:
                raise ValueError(f"Duplicate joint name {joint['name']}")
            seen.add(joint["name"])
            joints.append(joint)
        except (ValueError, TypeError) as error:
            label = raw.get("name", i) if isinstance(raw, dict) else i
            issues.append(f"Skipped constraint {label}. {error}")
            skipped["Invalid or unresolved joint"] += 1
    if not bodies:
        return {}
    g = number(data.get("gravity_z", -980), -1e5, 1e5, "gravity_z") * -0.01
    doc["chaos"] = {"gravity": g, "joints": joints}
    if counts["approximations"]:
        issues.append(
            f"{counts['approximations']} colliders use bounds. See actors in report.json."
        )
    extra = {}
    if capsules := sum(b["shape"] == "capsule" for b in bodies.values()):
        extra["capsules"] = capsules
    if limited := sum("angular_limits" in j for j in joints):
        extra["angular_limits"] = limited
    if motors := sum("twist_motor" in j for j in joints):
        extra["motors"] = motors
    if sliders := sum(j["kind"] == "slider" for j in joints):
        extra["sliders"] = sliders
    return {
        **extra,
        "dynamic_bodies": counts["dynamic"],
        "fixed_bodies": counts["fixed"],
        "joints": len(joints),
        "approximate_colliders": counts["approximations"],
        "disabled_colliders": counts["disabled"],
    }


def body_values(actor, body):
    if not isinstance(body, dict) or body.get("shape") not in SHAPES:
        raise ValueError("Expected a box, capsule or sphere body")
    if actor.get("body", "ghost") != "ghost" or actor.get("action", "still") != "still":
        raise ValueError(
            "Use a single source for rigid motion. Remove the imported physics first."
        )
    if actor["asset"] in ("light", "spawn"):
        raise ValueError("A collider needs a renderable mesh")
    scale = actor.get("scale", [1, 1, 1])
    center = vector(body.get("center", ZERO), -1e6, 1e6, "local collider center")
    offset = [v * s for v, s in zip(center, scale)]
    if actor.get("mirror_x"):
        offset[0] *= -1
    vector(offset, -1e6, 1e6, "scaled collider center")
    shape = body["shape"]
    if shape == "capsule":
        r = number(body.get("radius"), 1e-8, 1e6, "radius")
        half = number(body.get("half_length"), 0, 1e6, "half length")
        height = max(0.001, (half + r) * scale[1])
        radius = min(height, max(0.001, r * max(scale[0], scale[2])))
        extent = [radius, max(0.0005, height - radius), radius]
    elif shape == "sphere":
        extent = [number(body.get("radius"), 1e-8, 1e6, "radius") * min(scale)] * 3
    else:
        half = vector(body.get("half"), 1e-8, 1e6, "box half extents")
        extent = [v * s for v, s in zip(half, scale)]
    vector(extent, 0.0001, 1e6, "scaled collider size")
    mass = body.get("mass", 0)
    return [
        SHAPES[shape],
        *extent,
        *offset,
        number(mass, 0.0001 if mass else 0, 1e9, "mass"),
        number(body.get("friction", 0.7), 0, 4, "friction"),
        number(body.get("restitution", 0.3), 0, 1, "restitution"),
        int(flag(body, "gravity", True)),
        number(body.get("linear_damping", 0.01), 0, 1e6, "linear_damping"),
        number(body.get("angular_damping", 0), 0, 1e6, "angular_damping"),
        *vector(body.get("velocity", ZERO), -1e6, 1e6, "velocity"),
        *vector(body.get("angular_velocity", ZERO), -1e6, 1e6, "angular velocity"),
    ]


def limit_row(joint):
    """Convert UE twist, swing2 and swing1 half angles to solver radians."""
    if joint["kind"] != "ball":
        raise ValueError("Angular limits require a ball joint")
    angles = vector(joint["angular_limits"], 0, 180, "angular limits")
    x, y = (vector(joint.get(k), -1e6, 1e6, k) for k in ("frame_x", "frame_y"))
    nx, ny = math.hypot(*x), math.hypot(*y)
    cross = [x[i-2] * y[i-1] - x[i-1] * y[i-2] for i in range(3)]
    if min(nx, ny) < 1e-5 or math.hypot(*cross) < 1e-4 * nx * ny:
        raise ValueError("Joint frame requires two non-parallel axes")
    return [joint["name"], *x, *y, *map(math.radians, angles)]


def motor_row(joint):
    """Twist speed is A relative to B, in rad/s in the editable project."""
    motor = joint["twist_motor"]
    if not isinstance(motor, dict):
        raise TypeError("Expected a twist motor object")
    if joint["kind"] != "hinge" and not (
        joint["kind"] == "ball" and joint.get("angular_limits", [0])[0] > 0
    ):
        raise ValueError("A twist motor needs a hinge or a movable framed twist axis")
    speed = number(motor.get("target"), -1e5, 1e5, "motor speed")
    # The runtime moves any world endpoint into B when creating its joint.
    return [
        joint["name"],
        -speed if joint["a"] is None else speed,
        number(motor.get("damping"), 0, 1e15, "motor damping"),
        number(motor.get("limit", 0), 0, 1e15, "motor limit"),
        int(flag(motor, "acceleration", True)),
    ]


def joint_row(joint, bodies):
    if not isinstance(joint, dict) or joint.get("kind") not in JOINTS:
        raise ValueError("Expected a hinge, weld, ball or slider joint")
    key = joint.get("name")
    if not isinstance(key, str) or not key or len(key) > 512:
        raise ValueError("A joint needs a unique name")
    for field in ("a", "b"):
        if field not in joint or (
            joint[field] is not None and joint[field] not in bodies
        ):
            raise ValueError(f"Unresolved body on {key}")
    a, b = joint["a"], joint["b"]
    if a == b or not any(bodies[k].get("mass", 0) for k in (a, b) if k is not None):
        raise ValueError("A joint requires distinct endpoints and a moving body")
    axis = vector(joint.get("axis", [1, 0, 0]), -1e6, 1e6, "joint axis")
    if joint["kind"] in ("hinge", "slider") and math.hypot(*axis) < 1e-6:
        raise ValueError(f"{joint['kind'].title()} axis must have a direction")
    if joint["kind"] != "slider" and "travel" in joint:
        raise ValueError("Only a slider joint can specify travel")

    def limit(field):
        # The solver tests accumulated impulse per fixed 90 Hz tick.
        # Zero in the packet means unbreakable. An authored zero threshold
        # must still break on the first nonzero load.
        if field not in joint:
            return 0
        return max(1e-12, number(joint[field], 0, 1e25, field) / 90)

    row = [
        key,
        a,
        b,
        JOINTS[joint["kind"]],
        *vector(joint.get("anchor"), -1e6, 1e6),
        *axis,
        limit("break_force"),
        limit("break_torque"),
        int(flag(joint, "disable_collision")),
    ]
    if joint["kind"] == "slider":
        row.append(
            number(joint["travel"], 1e-6, 1e6, "slider travel")
            if "travel" in joint else -1
        )
    return row


def attached_bodies(config):
    constrained = {joint[key] for joint in config.get("joints", []) for key in ("a", "b")}
    return constrained | {v["chassis"] for v in config.get("vehicles", [])}


def cook(doc, world, metadata):
    """Resolve actor groups after material splits, immediately before SCWORLD packing."""
    config = doc.get("chaos", {})
    if not isinstance(config, dict):
        raise TypeError("Expected a chaos settings object")
    bodies, rows, joints, sliders, seen = {}, [], [], [], set()
    for actor, meta in zip(doc["actors"], metadata, strict=True):
        if "physics" not in actor:
            continue
        key = actor["name"]
        body = bodies[key] = actor["physics"]
        rows.append([key, meta["first"], meta["count"], *body_values(actor, body)])
    constraints = config.get("joints", [])
    if not isinstance(constraints, list) or len(constraints) > 4096:
        raise ValueError("Expected up to 4,096 joints")
    for desc in constraints:
        row = joint_row(desc, bodies)
        if row[0] in seen:
            raise ValueError(f"Duplicate joint {row[0]}")
        seen.add(row[0])
        if desc["kind"] == "slider":
            sliders.append(row)
        else:
            joints.append(row)
    profile = {"bodies": rows, "joints": joints}
    frozen = [key for key, body in bodies.items() if flag(body, "start_frozen")]
    if frozen:
        if attached_bodies(config).intersection(frozen) or not all(bodies[k].get("mass") for k in frozen):
            raise ValueError("Only unconstrained dynamic props can start frozen")
        profile["start_frozen"] = frozen
    if sliders:
        profile["sliders"] = sliders
    limits = [limit_row(d) for d in constraints if "angular_limits" in d]
    if limits:
        profile["limits"] = limits
    motors = [motor_row(d) for d in constraints if "twist_motor" in d]
    if motors:
        profile["motors"] = motors
    # Allow an explicit test impact even if already broken pieces remain
    # supported by gravity and their neighbours. Do not disturb them on load.
    for joint in reversed(constraints):
        if joint["kind"] != "weld" or not {"break_force", "break_torque"}.intersection(joint):
            continue
        target = next((k for k in (joint["b"], joint["a"]) if k and bodies[k].get("mass")), None)
        if target:
            profile["impact"] = [target, bodies[target]["mass"]]
            break
    if config.get("vehicles"):
        from .chaos_vehicle import cook as cook_vehicles

        profile["vehicles"] = cook_vehicles(doc, metadata)
    if config.get("fields"):
        from .chaos_fields import cook as cook_fields

        profile["fields"] = cook_fields(config["fields"], bodies, config.get("channels"))
    if config.get("channels"):
        from .chaos_channels import cook as cook_channels

        profile["channels"] = cook_channels(config["channels"], bodies)
    if config.get("heightfield"):
        from .chaos_heightfield import cook as cook_heightfield

        profile["heightfield"] = cook_heightfield(config["heightfield"], world, metadata)
    if rows or profile.get("channels") or profile.get("heightfield"):
        if "ocean" in doc.get("unreal", {}):
            raise ValueError("OceanResearch uses its own boat simulation")
        world.settings[24] = number(config.get("gravity", 9.8), -1000, 1000, "gravity")
        return profile
    if config.get("vehicles"):
        raise ValueError("Vehicles require imported chassis bodies")
    return None
