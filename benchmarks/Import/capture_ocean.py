"""Independent editor readback for the OceanResearch geometry checks, invoked by capture_ocean.sh."""
import json
import os
from pathlib import Path

import unreal as u


def xyz(v):
    return [v.x, v.y, v.z]


def transform(t):
    return dict(p=xyz(t.translation), q=xyz(t.rotation)+[t.rotation.w], s=xyz(t.scale3d))


def collision(mesh, subsystem):
    result = {}
    for key, method in (("simple", "get_simple_collision_count"),
                        ("convex", "get_convex_collision_count"),
                        ("complexity", "get_collision_complexity")):
        try:
            value = getattr(subsystem, method)(mesh)
            result[key] = str(value) if key == "complexity" else int(value)
        except Exception as exc:
            result[key] = None
            u.log_warning(f"Could not inspect {method}: {exc}")
    try:
        geometry = mesh.get_editor_property("body_setup").get_editor_property("agg_geom")
        result["elements"] = {}
        for name in ("sphere_elems", "box_elems", "sphyl_elems", "convex_elems"):
            result["elements"][name] = len(geometry.get_editor_property(name))
    except Exception as exc:
        u.log_warning(f"Could not read all collision shapes: {exc}")
    return result


def read_hull(folder, actor):
    hull, = [c for c in actor.get_components_by_class(u.StaticMeshComponent)
             if c.get_name() == "SM_Boat"]
    mesh = hull.get_editor_property("static_mesh")
    editor = (u.get_editor_subsystem(u.StaticMeshEditorSubsystem)
              or u.get_default_object(u.StaticMeshEditorSubsystem))
    bounds = mesh.get_bounds()
    sections = []
    for i in range(mesh.get_num_sections(0)):
        v, ix, n, uv, tangent = u.ProceduralMeshLibrary.get_section_from_static_mesh(mesh, 0, i)
        sections.append(dict(
            slot=int(editor.get_lod_material_slot(mesh, 0, i)),
            positions=[xyz(p) for p in v], indices=list(ix), normals=[xyz(p) for p in n],
            uv=[[t.x, t.y] for t in uv],
            tangents=[xyz(t.tangent_x)+[-1 if t.flip_tangent_y else 1] for t in tangent],
        ))
    (folder/"sections.json").write_text(json.dumps(sections, separators=(",", ":"), allow_nan=False))
    options = u.GLTFExportOptions()
    options.texture_image_format = u.GLTFTextureImageFormat.NONE
    options.bake_material_inputs = u.GLTFMaterialBakeMode.DISABLED
    options.export_vertex_colors = False
    options.use_mesh_quantization = False
    options.export_uniform_scale = .01
    options.default_level_of_detail = 0
    u.GLTFExporter.export_to_gltf(mesh, str(folder/"native.glb"), options, set())
    return dict(kind="hull", name=actor.get_name(), mesh=mesh.get_path_name(),
                placement=transform(hull.get_world_transform()), bounds=[xyz(bounds.origin), xyz(bounds.box_extent)],
                slots=[str(s.material_slot_name) for s in mesh.static_materials],
                collision=collision(mesh, editor))


def read_terrain(folder, actor):
    subsystem = u.get_editor_subsystem(u.LandscapeEditorSubsystem)
    layer, = actor.get_edit_layers()
    layer_name = layer.get_layer_name()
    size = subsystem.get_landscape_resolution(actor)
    raw = folder/"landscape.r16"
    subsystem.export_heightmap_to_file(actor, layer_name, str(raw))
    if raw.stat().st_size != size.x * size.y * 2:
        raise ValueError("Incomplete R16 export")
    components = [dict(base=[c.section_base_x, c.section_base_y],
                       placement=transform(c.get_world_transform()))
                  for c in actor.get_components_by_class(u.LandscapeComponent)]
    return dict(kind="terrain", name=actor.get_name(), path=actor.get_path_name(),
                layer=str(layer_name), resolution=[size.x, size.y],
                placement=transform(actor.get_actor_transform()),
                components=sorted(components, key=lambda a: a["base"]))


def run():
    level = os.environ["SCHWARTZ_MAP"]
    folder = Path(os.environ["SCHWARTZ_EXPORT"])
    if level != "/Game/Maps/L_Dev_Ocean" or any(folder.iterdir()):
        raise ValueError("Expected L_Dev_Ocean and a fresh destination")
    if not u.get_editor_subsystem(u.LevelEditorSubsystem).load_level(level):
        raise RuntimeError("Could not load L_Dev_Ocean")
    actors = u.get_editor_subsystem(u.EditorActorSubsystem).get_all_level_actors()
    hull, = [a for a in actors if a.get_class().get_name() == "BP_Boat_C"]
    ground, = [a for a in actors if isinstance(a, u.Landscape)]
    result = dict(version=1, source=dict(map=level, engine=u.SystemLibrary.get_engine_version()),
                  actors=[read_terrain(folder, ground), read_hull(folder, hull)])
    (folder/"scene.json").write_text(json.dumps(result, indent=2, allow_nan=False)+"\n")


run()
