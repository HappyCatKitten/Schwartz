"""Report Nanite selection and light mobility on an isolated Lower Sector map.

Launch via inspect_level.py. Only the local editor imports this module.
"""
import json
import os
from collections import Counter
from pathlib import Path

import unreal as u


def prop(obj, key, fallback=None):
    try:
        return obj.get_editor_property(key)
    except Exception:
        return fallback


def position(p):
    return [round(c, 6) for c in (p.x, p.y, p.z)]


def enum_name(value):
    return str(value).strip('<>').split(':')[0].split('.')[-1]


def main():
    level = os.environ["SCHWARTZ_MAP"]
    if not u.get_editor_subsystem(u.LevelEditorSubsystem).load_level(level):
        raise RuntimeError("Could not load " + level)
    subsys = u.get_editor_subsystem(u.EditorActorSubsystem)
    mesh_data, lights = {}, []
    counts = Counter()
    for actor in sorted(subsys.get_all_level_actors(), key=lambda a: a.get_path_name()):
        for c in actor.get_components_by_class(u.StaticMeshComponent):
            mesh = prop(c, "static_mesh")
            if not mesh:
                continue
            path = mesh.get_path_name().split(".")[0]
            key = "map" if path.startswith("/Game/LS_Mod/") else "other"
            options = prop(mesh, "nanite_settings")
            enabled = prop(options, "enabled")
            if enabled is None:
                try:
                    options = u.get_default_object(u.StaticMeshEditorSubsystem).get_nanite_settings(mesh)
                    enabled = prop(options, "enabled")
                except Exception:
                    pass
            entry = mesh_data.setdefault(path, dict(
                enabled=enabled, components=0, disallowed=0, visible=0,
                autoScreenSize=prop(mesh, "auto_compute_lod_screen_size"),
            ))
            entry["components"] += 1
            entry["disallowed"] += int(bool(prop(c, "disallow_nanite")))
            entry["visible"] += int(bool(prop(c, "visible")) and not prop(c, "hidden_in_game"))
            counts[key + "Components"] += 1
        for c in actor.get_components_by_class(u.LightComponentBase):
            color = prop(c, "light_color")
            lights.append(dict(
                name=actor.get_name(), kind=c.get_class().get_name(),
                positionCm=position(c.get_world_location()),
                intensity=prop(c, "intensity"), units=enum_name(prop(c, "intensity_units")),
                color=[color.r, color.g, color.b] if color else None,
                mobility=enum_name(prop(c, "mobility")), shadows=prop(c, "cast_shadows"),
                sourceWidth=prop(c, "source_width"), sourceHeight=prop(c, "source_height"),
                radius=prop(c, "attenuation_radius"), visible=prop(c, "visible"),
            ))
    for path, entry in mesh_data.items():
        key = "map" if path.startswith("/Game/LS_Mod/") else "other"
        counts[key + {True:"Enabled", False:"Disabled", None:"Unknown"}[entry["enabled"]]] += 1
    if not counts["mapComponents"]:
        raise RuntimeError("No map mesh components")
    data = dict(
        schema=1, map=level, engine=u.SystemLibrary.get_engine_version(),
        scope="Authored static mesh flags and light components. Runtime raster paths require a separate check.",
        counts=dict(sorted(counts.items())), meshes=dict(sorted(mesh_data.items())), lights=lights,
    )
    dest = Path(os.environ["SCHWARTZ_EXPORT"])
    (dest / "scene.json").write_text(json.dumps(data, indent=2, allow_nan=False) + "\n", encoding="utf-8")


main()
