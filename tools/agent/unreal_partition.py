"""Editor-only selection by actor bounds and coverage of saved actor descriptors.

No runtime streaming grid is inferred from filenames. An actor can have a
descriptor and still fail later material, component or gameplay conversion.
"""
from collections import Counter
import json
import math
import os


def prop(obj, key, default=None):
    try:
        return getattr(obj, key)
    except AttributeError:
        try:
            return obj.get_editor_property(key)
        except Exception:
            return default


def guid(value):
    # str(StructBase) can contain memory addresses in some editor versions.
    if value is None:
        return None
    parts = [prop(value, name) for name in "abcd"]
    if not all(isinstance(part, int) for part in parts):
        return None
    s = "".join(f"{n & 0xffffffff:08x}" for n in parts)
    return s if int(s, 16) else None


def desc_key(row):
    return guid(prop(row, "guid"))


def local_descriptor(desc):
    if prop(desc, "is_spatially_loaded", True):
        return True
    # A map can turn off runtime streaming on every mesh. Such meshes still
    # have authored bounds, and should not follow the sun into every export.
    cls = prop(desc, "native_class")
    name = cls.get_name() if cls and hasattr(cls, "get_name") else ""
    return name in {"StaticMeshActor", "SkeletalMeshActor", "LandscapeStreamingProxy",
                    "InstancedFoliageActor", "LevelInstance", "PackedLevelActor",
                    "DecalActor", "PlayerStart"}


def query_box(u, values):
    if (not isinstance(values, list) or len(values) != 6
            or not all(type(v) in (float, int) and math.isfinite(v) for v in values)
            or any(a >= b for a, b in zip(values[:3], values[3:]))):
        raise ValueError("Invalid World Partition region")
    bounds = u.Box(min=u.Vector(*values[:3]), max=u.Vector(*values[3:]))
    bounds.set_editor_property("is_valid", True)
    return bounds


def actors_and_coverage(u):
    subsystem = u.get_editor_subsystem(u.EditorActorSubsystem)
    region = json.loads(os.environ["SCHWARTZ_REGION_CM"]) if os.getenv("SCHWARTZ_REGION_CM") else None
    library = getattr(u, "WorldPartitionBlueprintLibrary", None)
    all_descs = library.get_actor_descs() if library else None
    if all_descs is None or not len(all_descs):
        if region is not None:
            raise RuntimeError("The selected map has no available World Partition descriptors. "
                               "Choose a partitioned map or omit --region-cm.")
        return list(subsystem.get_all_level_actors()), dict(available=False, region_cm=None)

    runtime = [d for d in all_descs if not prop(d, "actor_is_editor_only", False)]
    selected = runtime
    members = set()
    if region is not None:
        inside = library.get_intersecting_actor_descs(query_box(u, region))
        if inside is None:
            raise RuntimeError("World Partition region query failed")
        members = {desc_key(d) for d in inside}
        members.discard(None)
        selected = [d for d in runtime if desc_key(d) in members or not local_descriptor(d)]
        if not selected or not members:
            raise RuntimeError("No matching World Partition descriptors in this region")
        to_load = {desc_key(d): prop(d, "guid") for d in selected if desc_key(d)}
        if not to_load:
            raise RuntimeError("Requested descriptors are missing actor GUIDs")
        # UE may load extra dependencies. Restrict emitted spatial actors separately.
        library.load_actors(list(to_load.values()))

    loaded = list(subsystem.get_all_level_actors())
    keys = [guid(prop(actor, "actor_guid")) for actor in loaded]
    if region is not None and not any(keys):
        raise RuntimeError("Cannot match the loaded editor actors to region GUIDs")
    present = Counter(k for k in keys if k)
    requested = {desc_key(d) for d in selected if desc_key(d)}
    spatial = ({k for d in runtime if local_descriptor(d) and (k := desc_key(d))}
               if region is not None else set())
    actors = [a for k, a in zip(keys, loaded)
              if region is None or k not in spatial or k in requested]
    grids = Counter(str(prop(d, "runtime_grid", "")) or "Default" for d in selected)
    absent = []
    for d in selected:
        k = desc_key(d)
        if k and present[k]:
            present[k] -= 1
        else:
            absent.append(dict(guid=k, package=str(prop(d, "actor_package", "")),
                               grid=str(prop(d, "runtime_grid", "")), name=str(prop(d, "name", ""))))
    absent.sort(key=lambda d: (d["package"], d["name"], d["guid"] or ""))
    scope = "Editor actor descriptors, including non-spatial globals. Runtime cell IDs are unavailable."
    if region is not None:
        scope += (" The box selects spatial actors and known bounded actor types, even when streaming "
                  "is disabled. Other non-spatial actors and unmatched loaded actors are retained.")
    return actors, dict(
        available=True, region_cm=region, saved=len(all_descs), runtime=len(runtime),
        intersecting=len(members) if region else None,
        requested=len(selected), loaded_in_editor=len(loaded), selected_for_export=len(actors),
        observed=len(selected)-len(absent), unobserved=len(absent), grids=dict(sorted(grids.items())),
        outside=len(runtime)-len(selected), duplicate_descriptors=len(selected)-len(requested),
        missing_sample=absent[:16], missing_truncated=len(absent)>16, scope=scope)
