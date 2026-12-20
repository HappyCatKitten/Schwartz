"""Read authored rigid-body settings without running a simulation or loading Chaos plugins.

Called by the Unreal Python commandlet. Geometry stays in unscaled local cm,
joint anchors and axes use world space, and break thresholds retain Unreal units.
"""

import math
from collections import defaultdict


def prop(obj, field, default=None):
    if obj is None:
        return default
    try:
        return obj.get_editor_property(field)
    except Exception:  # noqa: BLE001 - Unreal raises bare Exception for unavailable editor fields.
        return getattr(obj, field, default)


def call(obj, method, *args):
    try:
        return getattr(obj, method)(*args)
    except Exception:  # noqa: BLE001 - Optional reflected methods can be inaccessible in commandlets.
        return None


def number(value):
    return type(value) in (float, int) and math.isfinite(value)


def xyz(vector):
    values = [vector.x, vector.y, vector.z]
    if not all(map(number, values)):
        raise ValueError("nonfinite vector")
    return values


def enum_name(value):
    label = str(getattr(value, "name", value))
    return label.split(":")[0].split(".")[-1].replace("_", "").lower()


def has_collision(mode):
    # Probe-only contacts have no physical response.
    return enum_name(mode) not in {
        "nocollision",
        "queryonly",
        "probeonly",
        "queryandprobe",
    }


ELEMENTS = (
    "box",
    "sphere",
    "sphyl",
    "convex",
    "tapered_capsule",
    "level_set",
    "skinned_level_set",
    "ml_level_set",
    "skinned_triangle_mesh",
)


def shape(mesh, setup):
    aggregate = prop(setup, "agg_geom")
    elements = [
        (kind, item)
        for kind in ELEMENTS
        for item in prop(aggregate, kind + "_elems", ())
    ]
    enabled = [
        (k, e) for k, e in elements if has_collision(prop(e, "collision_enabled"))
    ]
    if "usecomplexassimple" in enum_name(prop(setup, "collision_trace_flag")):
        reason = "complex collision"
    elif elements and not enabled:
        return {"collision": False}
    elif len(enabled) != 1:
        reason = "compound collision" if enabled else "no simple shape available"
    else:
        kind, elem = enabled[0]
        if kind == "sphere":
            radius = prop(elem, "radius")
            if number(radius) and radius > 0:
                return {
                    "shape": "sphere",
                    "center": xyz(prop(elem, "center")),
                    "radius": radius,
                    "half": [radius] * 3,
                }
        if kind == "sphyl":
            rot = prop(elem, "rotation")
            radius, length = prop(elem, "radius"), prop(elem, "length")
            if (number(radius) and radius > 0 and number(length) and length >= 0
                    and (rot is None or max(abs(rot.roll), abs(rot.pitch)) < 1e-5)):
                return {"shape": "capsule", "center": xyz(prop(elem, "center")),
                        "radius": radius, "half_length": length * 0.5}
        if kind == "box":
            rot = prop(elem, "rotation")
            dimensions = [prop(elem, field) for field in ("x", "y", "z")]
            if all(number(n) and n > 0 for n in dimensions) and (
                rot is None
                or all(abs(a) < 1.0e-5 for a in (rot.roll, rot.pitch, rot.yaw))
            ):
                return {
                    "shape": "box",
                    "center": xyz(prop(elem, "center")),
                    "half": [n * 0.5 for n in dimensions],
                }
            kind = "rotated box"
        reason = kind
    bounds = mesh.get_bounds()
    return {
        "shape": "box",
        "center": xyz(bounds.origin),
        "half": xyz(bounds.box_extent),
        "approximation": f"Used mesh bounds for {reason}.",
    }


def body_settings(component, default_material=None):
    body = prop(component, "body_instance")
    mesh = prop(component, "static_mesh")
    if body is None or mesh is None:
        return None
    setup = prop(mesh, "body_setup")
    mode = call(component, "get_collision_enabled")
    if mode is None:
        mode = prop(body, "collision_enabled")
    out = {
        "collision": has_collision(mode),
        "gravity": bool(prop(body, "enable_gravity", True)),
    }
    for key in ("ignore_radial_force", "ignore_radial_impulse"):
        if prop(component, key, False):
            out[key] = True
    out.update(shape(mesh, setup))
    # is_simulating_physics() reports the live scene, which can be absent in a commandlet.
    out["simulate"] = out["collision"] and bool(prop(body, "simulate_physics", False))
    if out["collision"] and enum_name(prop(component, "mobility")) == "movable":
        out["movable"] = True
    material = (
        prop(body, "phys_material_override")
        or prop(setup, "phys_material")
        or prop(call(component, "get_material", 0), "phys_material")
        or default_material
    )
    for obj, field in (
        (body, "linear_damping"),
        (body, "angular_damping"),
        (material, "friction"),
        (material, "restitution"),
    ):
        value = prop(obj, field)
        if number(value) and value >= 0:
            out[field] = value
    mass = (
        prop(body, "mass_in_kg_override")
        if prop(body, "override_mass")
        else call(component, "get_mass")
        if out["simulate"] or out.get("movable")
        else None
    )
    if number(mass) and mass > 0:
        out["mass_kg"] = mass
    return out


def motion(obj, field):
    label = enum_name(prop(obj, field))
    for mode in ("locked", "free", "limited"):
        if label.endswith(mode):
            return mode
    raise ValueError(f"unreadable {field}")


def endpoint(joint, side, component, bone, names):
    if str(bone) not in ("None", ""):
        raise ValueError("bone constraints require a skeletal rig")
    if component is None:
        actor = prop(joint, "constraint_actor" + side)
        slot = prop(joint, "component_name" + side)
        ref = prop(slot, "component_name")
        if str(ref) not in ("None", ""):
            raise ValueError(f"cannot resolve component {ref}")
        if actor is None:
            return None
        component = call(actor, "get_root_component") or prop(actor, "root_component")
    rows = names.get(call(component, "get_path_name"), [])
    if len(rows) != 1:
        raise ValueError("each constrained component must resolve to one exported body")
    return rows[0]


def twist_motor(profile, label, warnings):
    """Keep authored drive units here. The project importer converts to SI."""
    drive = prop(profile, "angular_drive")
    if not drive:
        return None
    twist = prop(drive, "twist_drive")
    swing = prop(drive, "swing_drive")
    slerp = prop(drive, "slerp_drive")
    if enum_name(prop(drive, "angular_drive_mode")) != "twistandswing":
        if prop(slerp, "enable_velocity_drive") or prop(slerp, "enable_position_drive"):
            warnings.add(f"{label} SLERP drive omitted. Only twist velocity motors transfer.")
        return None
    if prop(swing, "enable_velocity_drive") or prop(swing, "enable_position_drive"):
        warnings.add(f"{label} swing drive omitted.")
    if prop(twist, "enable_position_drive"):
        warnings.add(f"{label} twist orientation drive omitted.")
    if not prop(twist, "enable_velocity_drive"):
        return None
    speed = prop(prop(drive, "angular_velocity_target"), "x")
    damping = prop(twist, "damping")
    cap = prop(twist, "max_force")
    if not all(map(number, (speed, damping, cap))) or damping <= 0 or cap < 0:
        warnings.add(f"{label} has an unreadable or inactive twist velocity drive.")
        return None
    return {
        "target_rps": speed,
        "damping": damping,
        "max_force": cap,
        "acceleration": bool(prop(drive, "acceleration_mode", True)),
    }


def slider_travel(joint, linear, state, label, warnings):
    """Unreal's limit is a distance from the reference point in either direction."""
    if state == "free":
        return None
    travel = prop(linear, "limit")
    if not number(travel) or travel < 0:
        raise ValueError("invalid slider travel")
    if prop(prop(joint, "constraint_instance"), "scale_linear_limits", True):
        scale = prop(call(joint, "get_world_transform"), "scale3d")
        if scale is not None:
            travel *= min(map(abs, xyz(scale)))
    if prop(linear, "soft_constraint"):
        if prop(linear, "stiffness") == 0 and prop(linear, "damping") == 0:
            return None
        warnings.add(f"{label} approximates soft slider stops with hard stops.")
    if prop(linear, "restitution", 0):
        warnings.add(f"{label} slider stops omit restitution.")
    # UE locks linear motion below its 0.1 cm minimum size.
    return 0 if travel < 0.1 else travel


def constraint(joint, label, names, warnings):
    first, bone1, second, bone2 = joint.get_constrained_components()
    a = endpoint(joint, "1", first, bone1, names)
    b = endpoint(joint, "2", second, bone2, names)
    if a == b:
        raise ValueError(
            "the joint needs two distinct bodies or one body and the world"
        )

    profile = prop(prop(joint, "constraint_instance"), "profile_instance")
    linear = prop(profile, "linear_limit")
    linear_axes = [motion(linear, k + "_motion") for k in "xyz"]
    sliding = [i for i, state in enumerate(linear_axes) if state != "locked"]
    swing = prop(profile, "cone_limit")
    twist = prop(profile, "twist_limit")
    # UE swing1 rotates about local Z. Swing2 rotates about Y and twist about X.
    axes = [
        (motion(twist, "twist_motion"), "get_forward_vector"),
        (motion(swing, "swing1_motion"), "get_up_vector"),
        (motion(swing, "swing2_motion"), "get_right_vector"),
    ]
    moving = [axis for state, axis in axes if state != "locked"]
    if sliding and (moving or len(sliding) != 1):
        raise ValueError("translating joints need one sliding axis and locked rotation")
    kind = ("weld", "hinge", "ball", "ball")[len(moving)]
    limits = {}
    motor = twist_motor(profile, label, warnings)
    if motor and axes[0][0] == "locked":
        warnings.add(f"{label} locked twist axis disables its motor.")
        motor = None
    if len(moving) == 2 or any(mode == "limited" for mode, _ in axes) or (motor and kind == "ball"):
        # The solver orders axes X, Y, Z. The reflected UE cone lists Z first.
        def angle(mode, obj, key):
            if mode == "limited":
                return prop(obj, key + "_limit_degrees")
            return 180 if mode == "free" else 0

        angles = [
            angle(axes[0][0], twist, "twist"),
            angle(axes[2][0], swing, "swing2"),
            angle(axes[1][0], swing, "swing1"),
        ]
        x, y = call(joint, "get_forward_vector"), call(joint, "get_right_vector")
        if x is not None and y is not None and all(number(a) and 0 <= a <= 180 for a in angles):
            kind = "ball"
            limits = dict(angular_limits=angles, frame_x=xyz(x), frame_y=xyz(y))
        else:
            warnings.add(
                f"{label} approximated as a {kind}. Recreate angular stops separately."
            )
    direction = moving[0] if kind == "hinge" else "get_forward_vector"
    if sliding:
        i = sliding[0]
        direction = ("get_forward_vector", "get_right_vector", "get_up_vector")[i]
        travel = slider_travel(joint, linear, linear_axes[i], label, warnings)
        if travel != 0:
            kind = "slider"
            if travel is not None:
                limits["travel"] = travel
        drive = prop(prop(profile, "linear_drive"), "xyz"[i] + "_drive")
        if prop(drive, "enable_velocity_drive") or prop(drive, "enable_position_drive"):
            warnings.add(f"{label} slider omits its linear drive.")
    axis = call(joint, direction)
    out = {
        "name": label,
        "a": a,
        "b": b,
        "kind": kind,
        **limits,
        "p": xyz(joint.get_world_location()),
        "axis": xyz(axis),
        "disable_collision": bool(prop(profile, "disable_collision", False)),
    }
    if motor:
        if kind == "hinge" or limits:
            out["twist_motor"] = motor
        else:
            warnings.add(f"{label} has no usable frame for its twist motor.")
    for prefix, field in (("linear", "break_force"), ("angular", "break_torque")):
        value = prop(profile, prefix + "_break_threshold")
        if prop(profile, prefix + "_breakable") and number(value) and value >= 0:
            out[field] = value
    return out


UNSUPPORTED = {
    "geometrycollection": "Geometry collections need static fracture pieces and separate rigid bodies.",
    "chaosvehicle": "Chaos vehicle movement needs a separately configured vehicle controller.",
    "chaoswheeledvehicle": "Chaos vehicle movement needs a separately configured vehicle controller.",
    "fieldsystem": "Field System graphs and Blueprint triggers require a gameplay port.",
    "chaoscloth": "No cloth surface was extracted. Check LOD 0 simulation data and enable the SchwartzCloth editor bridge.",
}


def gravity(ue, actors):
    settings = (
        call(call(actors[0], "get_world"), "get_world_settings") if actors else None
    )
    if prop(settings, "global_gravity_set"):
        return prop(settings, "global_gravity_z")
    defaults = call(ue, "get_default_object", getattr(ue, "PhysicsSettings", None))
    return prop(defaults, "default_gravity_z")


def radial(actor, comp, data, warnings, ue, channel_reader):
    name = actor.get_name() + "." + comp.get_name()
    falloff = enum_name(prop(comp, "falloff"))
    if falloff not in ("riflinear", "rifconstant", "linear", "constant"):
        raise ValueError(f"unrecognised radial falloff {falloff}")
    channels = prop(comp, "object_types_to_affect")
    if channels is not None and not len(channels):
        warnings.add(f"Skipped {name} with empty object mask.")
        return False
    owner = actor.get_name()
    ignored = []
    if prop(comp, "ignore_owning_actor", False):
        ignored = [r["name"] for r in data["actors"] if r.get("actor") == owner]
    field = dict(
        name=name,
        center=xyz(comp.get_world_location()),
        radius=prop(comp, "radius"),
        linear=falloff.endswith("linear"),
        active=bool(prop(comp, "auto_activate", True)),
        force=prop(comp, "force_strength"),
        impulse=prop(comp, "impulse_strength"),
        velocity_change=bool(prop(comp, "impulse_vel_change", False)),
        ignored=ignored,
    )
    field.update(channel_reader["radial_filter"](ue, comp, warnings))
    data.setdefault("fields", []).append(field)
    warnings.add(
        "Radial fields act on dynamic bodies at fixed world positions. Check the report for converted FireImpulse triggers."
    )
    return True


def cloth_surfaces(ue, actor, parts, data, warnings):
    bridge = getattr(ue, "SchwartzClothLibrary", None)
    if not bridge or prop(actor, "hidden", False):
        return False
    classes = tuple(
        t
        for t in (
            getattr(ue, "ChaosClothComponent", None),
            getattr(ue, "SkeletalMeshComponent", None),
        )
        if t
    )
    found = False
    for part in parts:
        if (
            not isinstance(part, classes)
            or prop(part, "is_editor_only")
            or prop(part, "hidden_in_game")
            or not prop(part, "visible", True)
        ):
            continue
        try:
            for i, panel in enumerate(bridge.read_panels(part)):
                name = f"{actor.get_name()}.{part.get_name()}.{i}"
                positions = [xyz(p) for p in panel.positions]
                pins = list(panel.pins)
                if not panel.has_max_distance:
                    warnings.add(
                        f"{name} has no MaxDistance mask. All particles are free."
                    )
                data.setdefault("cloth", []).append(
                    dict(
                        name=name,
                        label=actor.get_actor_label(),
                        positions=positions,
                        indices=list(panel.indices),
                        pins=pins,
                    )
                )
                found = True
        except Exception as exc:
            warnings.add(f"Skipped cloth component {part.get_name()}: {exc}")
    return found


def collect(ue, actors, components, data, scene=None, patch_glb=None):
    """Attach metadata only to rows that survived mesh export."""
    warnings = set(data["warnings"])
    names = defaultdict(list)
    material = call(ue, "get_default_object", getattr(ue, "PhysicalMaterial", None))
    acceleration = gravity(ue, actors)
    if number(acceleration):
        data["gravity_z"] = acceleration
    for row in data["actors"]:
        comp = components.get(row["name"])
        if comp is None:
            continue
        try:
            body = body_settings(comp, material)
            if body is not None:
                row["physics"] = body
                names[comp.get_path_name()].append(row["name"])
                if body["simulate"] and "approximation" in body:
                    warnings.add(f"{row['name']} {body['approximation']}")
        except Exception as exc:  # noqa: BLE001 - A bad native component must not lose the map.
            warnings.add(f"Skipped physics for {row['name']}: {exc}")

    joints = data["constraints"] = []
    radial_type = getattr(ue, "RadialForceComponent", None)
    joint_type = getattr(ue, "PhysicsConstraintComponent", None)
    component_type = getattr(ue, "ActorComponent", None)
    fracture_type = getattr(ue, "GeometryCollectionComponent", None)
    fracture_export = None
    import runpy
    from pathlib import Path

    channels = runpy.run_path(str(Path(__file__).with_name("unreal_channels.py")))
    read_bones = runpy.run_path(str(Path(__file__).with_name("unreal_ragdoll.py")))["collect"] if scene else None
    vehicles = {v["name"] for v in data.get("vehicles", ())}
    for actor in actors:
        if prop(actor, "is_editor_only_actor", False) or (
            vehicles and actor.get_name() in vehicles
        ):
            continue
        parts = call(actor, "get_components_by_class", component_type) or ()
        resolved = False
        for part in parts:
            if not (scene and fracture_type and isinstance(part, fracture_type)):
                continue
            try:
                if fracture_export is None:
                    import runpy
                    from pathlib import Path

                    path = Path(__file__).with_name("unreal_fracture.py")
                    fracture_export = runpy.run_path(str(path))["export_collection"]
                fracture_export(
                    ue, actor, part, scene, patch_glb, data, prop, call, warnings
                )
                resolved = True
            except Exception as exc:
                warnings.add(f"Skipped collection {part.get_path_name()}: {exc}")
        fabric = cloth_surfaces(ue, actor, parts, data, warnings)
        ragdoll = read_bones and read_bones(ue, actor, parts, scene, patch_glb, data, prop, call, warnings)
        if resolved or fabric or ragdoll:
            key = actor.get_class().get_name()
            if data["unsupported"].get(key):
                data["unsupported"][key] -= 1
                if not data["unsupported"][key]:
                    del data["unsupported"][key]
        for obj in (actor, *parts):
            cls = obj.get_class().get_name().lower()
            for keyword, message in UNSUPPORTED.items():
                if keyword in cls and not (
                    keyword == "geometrycollection"
                    and resolved
                    or keyword == "chaoscloth"
                    and fabric
                ):
                    warnings.add(message)
            if "skeletalmesh" in cls:
                mesh = prop(obj, "skeletal_mesh_asset") or prop(obj, "skeletal_mesh")
                if not fabric and prop(mesh, "mesh_clothing_assets"):
                    warnings.add(UNSUPPORTED["chaoscloth"])
        before = len(joints)
        exported_field = False
        for comp in parts:
            if (
                radial_type
                and isinstance(comp, radial_type)
                and not prop(comp, "is_editor_only")
            ):
                try:
                    exported_field |= radial(actor, comp, data, warnings, ue, channels)
                except Exception as exc:
                    warnings.add(f"Skipped radial force {comp.get_name()}: {exc}")
            if (
                joint_type is None
                or not isinstance(comp, joint_type)
                or prop(comp, "is_editor_only")
            ):
                continue
            label = actor.get_name() + "." + comp.get_name()
            try:
                joints.append(constraint(comp, label, names, warnings))
            except Exception as exc:  # noqa: BLE001 - Report native errors per joint.
                warnings.add(f"Skipped constraint {label}: {exc}")
        # A standalone joint has no mesh and is normally hidden in game.
        # Remove the visual pass's skip only after it has exported successfully.
        if (
            len(joints) > before
            and actor.get_class().get_name() == "PhysicsConstraintActor"
            or exported_field
            and actor.get_class().get_name() == "RadialForceActor"
        ):
            hidden = prop(actor, "hidden", False)
            counts = data["skipped" if hidden else "unsupported"]
            key = "hidden actor" if hidden else actor.get_class().get_name()
            if counts.get(key):
                counts[key] -= 1
                if counts[key] == 0:
                    del counts[key]
    import runpy
    from pathlib import Path

    channels["collect"](ue, components, data, warnings, actors)
    data["warnings"] = sorted(warnings)
