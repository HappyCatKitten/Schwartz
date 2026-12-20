"""Editor-only Chaos Vehicles adapter. Runs under Unreal Python via runpy."""

import hashlib
import json
import struct
from math import dist


def prop(obj, key, default=None):
    try:
        return obj.get_editor_property(key)
    except Exception:
        return default


def xyz(v):
    return [v.x, v.y, v.z]


def pose(t):
    return dict(p=xyz(t.translation), q=[*xyz(t.rotation), t.rotation.w], s=xyz(t.scale3d))


def wheel(u, setup, skeleton):
    obj = u.get_default_object(prop(setup, "wheel_class"))
    bone = prop(setup, "bone_name")
    position = u.Vector(0, 0, 0)
    if str(bone) not in ("None", ""):
        if not skeleton or not skeleton.does_socket_exist(bone):
            raise ValueError(f"unresolved wheel socket {bone}")
        position = skeleton.get_socket_transform(bone, u.RelativeTransformSpace.RTS_COMPONENT).translation
    position += prop(setup, "additional_offset") + prop(obj, "offset")
    keys = ("wheel_radius wheel_width max_steer_angle affected_by_steering affected_by_engine "
            "affected_by_brake max_brake_torque spring_rate spring_preload suspension_max_raise "
            "suspension_max_drop suspension_damping_ratio friction_force_multiplier")
    return dict(bone=str(bone), p=xyz(position), **{k: obj.get_editor_property(k) for k in keys.split()})


def settings(u, actor, movement):
    t = actor.get_actor_transform()
    if any(abs(s - 1) > 1e-4 for s in xyz(t.scale3d)):
        raise ValueError("scaled vehicle actors require manual setup")
    skeleton = actor.get_component_by_class(u.SkeletalMeshComponent)
    setups = prop(movement, "wheel_setups", [])
    if len(setups) != 4:
        raise ValueError(f"expected four wheel setups, found {len(setups)}")
    engine = prop(movement, "engine_setup")
    transmission = prop(movement, "transmission_setup")
    return dict(
        name=actor.get_name(), label=actor.get_actor_label(), cls=actor.get_class().get_name(),
        **pose(t), mass=prop(movement, "mass"), chassis_width=prop(movement, "chassis_width"),
        chassis_height=prop(movement, "chassis_height"),
        wheels=[wheel(u, w, skeleton) for w in setups],
        max_torque=prop(engine, "max_torque", 0), max_rpm=prop(engine, "max_rpm", 0),
        final_ratio=prop(transmission, "final_ratio", 1),
        efficiency=prop(transmission, "transmission_efficiency", 1),
        gears=list(prop(transmission, "forward_gear_ratios", [])),
    )


def frame(u, actor, component, pivot):
    """glTF column-major transform from component space into chassis space."""
    local = component.get_world_transform()
    owner = actor.get_actor_transform()

    def convert(x, y, z):
        p = owner.inverse_transform_location(local.transform_location(u.Vector(x, y, z)))
        return [(p.y - pivot[1]) * .01, (p.z - pivot[2]) * .01, (pivot[0] - p.x) * .01]

    origin = convert(0, 0, 0)
    matrix = []
    for axis in ((100, 0, 0), (0, 0, 100), (0, 100, 0)):
        matrix.extend(a - b for a, b in zip(convert(*axis), origin))
        matrix.append(0)
    return [*matrix, *origin, 1]


def chassis(u, actor, components, pivot, scene, patch_glb):
    """Join rigid LOD0 component primitives under a single, recentered chassis."""
    opt = u.GLTFExportOptions()
    opt.bake_material_inputs = u.GLTFMaterialBakeMode.DISABLED
    opt.texture_image_format = u.GLTFTextureImageFormat.NONE
    opt.export_vertex_colors = False
    opt.use_mesh_quantization = False
    opt.export_uniform_scale = .01
    opt.default_level_of_detail = 0
    key = actor.get_path_name() + "#chassis"
    path = scene.folder / "glb" / ("car-" + hashlib.sha256(key.encode()).hexdigest()[:16] + ".glb")
    doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=[])],
               nodes=[], meshes=[], accessors=[], bufferViews=[])
    blob = bytearray()
    mats = []
    for comp in components:
        mesh = comp.get_editor_property("static_mesh")
        path.unlink(missing_ok=True)
        u.GLTFExporter.export_to_gltf(mesh, str(path), opt, set())
        raw = path.read_bytes()
        n = struct.unpack_from("<I", raw, 12)[0]
        part = json.loads(raw[20:20+n])
        if raw[24+n:28+n] != b"BIN\0" or len(part["meshes"]) != 1:
            raise ValueError("unexpected component GLB layout")
        base = len(doc["accessors"])
        for accessor in part["accessors"]:
            accessor["bufferView"] += len(doc["bufferViews"])
            doc["accessors"].append(accessor)
        for view in part["bufferViews"]:
            view["byteOffset"] = view.get("byteOffset", 0) + len(blob)
            doc["bufferViews"].append(view)
        blob.extend(raw[28+n:])
        prims = part["meshes"][0]["primitives"]
        for i, p in enumerate(prims):
            p["indices"] += base
            p["attributes"] = {k: v + base for k, v in p["attributes"].items()}
            p["material"] = len(mats)
            mats.append(comp.get_material(min(i, comp.get_num_materials() - 1)))
        doc["scenes"][0]["nodes"].append(len(doc["nodes"]))
        doc["nodes"].append(dict(name=comp.get_name(), mesh=len(doc["meshes"]),
                                 matrix=frame(u, actor, comp, pivot)))
        doc["meshes"].append(dict(primitives=prims))
    doc["buffers"] = [dict(byteLength=len(blob))]
    header = json.dumps(doc, allow_nan=False).encode()
    header += b" " * (-len(header) % 4)
    path.write_bytes(struct.pack("<4sIII4s", b"glTF", 2, 28 + len(header) + len(blob),
                                 len(header), b"JSON") + header +
                     struct.pack("<I4s", len(blob), b"BIN\0") + blob)
    count = patch_glb(path, [scene.materials.convert(m) for m in mats], scene.warnings)
    scene.meshes[key] = dict(file=path.relative_to(scene.folder).as_posix(), name="CarChassis",
                             source=actor.get_path_name(), triangles=count,
                             materials=[m.get_path_name() if m else None for m in mats])
    return key


def visuals(u, actor, data, scene, patch_glb):
    owner = actor.get_actor_transform()
    wheels = data["wheels"]
    shell = []
    for comp in actor.get_components_by_class(u.StaticMeshComponent):
        mesh = prop(comp, "static_mesh")
        if not mesh or not prop(comp, "visible", True) or prop(comp, "hidden_in_game"):
            continue
        t = comp.get_world_transform()
        pos = xyz(owner.inverse_transform_location(t.translation))
        closest = min(wheels, key=lambda w: dist(pos, w["p"]))
        if dist(pos, closest["p"]) < closest["wheel_radius"] * .6:
            if "visual" not in closest:
                mats = list(comp.get_materials())
                key = mesh.get_path_name() + "#" + str([m.get_path_name() if m else None for m in mats])
                scene.pending.setdefault(key, (mesh, mats))
                closest["visual"] = dict(mesh=key, **pose(t))
            continue
        shell.append(comp)
    if shell:
        pivot = [sum(w["p"][i] for w in wheels) / 4 for i in range(3)]
        pivot[2] += data["chassis_height"] * .20
        data["pivot"] = pivot
        data["mesh"] = chassis(u, actor, shell, pivot, scene, patch_glb)


def collect(u, actors, scene, patch_glb):
    cls = getattr(u, "ChaosWheeledVehicleMovementComponent", None)
    if not cls:
        return {}
    vehicles = {}
    for actor in sorted(actors, key=lambda a: a.get_path_name()):
        movement = actor.get_component_by_class(cls)
        if not movement or prop(actor, "is_editor_only_actor") or prop(actor, "hidden"):
            continue
        try:
            data = settings(u, actor, movement)
        except Exception as exc:
            scene.warnings.add(f"Static vehicle {actor.get_actor_label()}: {exc}")
            continue
        try:
            visuals(u, actor, data, scene, patch_glb)
        except Exception as exc:
            scene.warnings.add(f"Vehicle visuals incomplete for {actor.get_actor_label()}: {exc}")
        vehicles[actor.get_name()] = data
    return vehicles
