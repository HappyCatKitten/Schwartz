"""Read the actual per-component collision settings resolved by Unreal Editor.

Runs inside the editor without importing the offline Python toolkit. The optional
native reader exposes channels hidden from the reflected Python enum.
"""


def _flag(component, field):
    try:
        return bool(component.get_editor_property(field))
    except Exception:
        return False


def radial_filter(ue, component, warnings):
    """Translate EObjectTypeQuery indices into ECollisionChannel slots."""
    reader = getattr(
        getattr(ue, "SchwartzChannelsLibrary", None), "read_radial_channels", None
    )
    if reader:
        slots = set(reader(component))
    else:
        # CollisionProfile registers built-ins first, omitting Visibility and
        # Camera. Custom entries depend on project settings, never guess them.
        builtin = (0, 1, 2, 5, 6, 7)
        try:
            queries = {
                v.value for v in component.get_editor_property("object_types_to_affect")
            }
        except Exception as exc:
            raise ValueError(
                "Unreadable object types. Enable --physics-bridges."
            ) from exc
        slots = {builtin[q] for q in queries if 0 <= q < len(builtin)}
        if len(slots) != len(queries):
            warnings.add(
                "Unresolved custom radial object types are excluded. Enable --physics-bridges to resolve them."
            )
    if not slots or any(type(slot) is not int or not 0 <= slot < 64 for slot in slots):
        raise ValueError(
            "No valid radial object channels. Check Object Types to Affect."
        )
    return {"object_channels": sorted(slots)}


def read(ue, component):
    native = getattr(ue, "SchwartzChannelsLibrary", None)
    if native:
        object_type, *responses = native.read_channels(component)
        by_slot = dict(enumerate(responses))
    else:
        object_type = component.get_collision_object_type().value
        by_slot = {
            channel.value: component.get_collision_response_to_channel(channel).value
            for channel in ue.CollisionChannel
            if 0 <= channel.value < 64
        }
    if not 0 <= object_type < 64 or not by_slot or len(by_slot) > 64:
        raise ValueError("Invalid Unreal collision object type or response table")
    if any(v not in (0, 1, 2) for v in by_slot.values()):
        raise ValueError("Unknown Unreal collision response")
    return {
        "profile": str(component.get_collision_profile_name()),
        "object": object_type,
        "query": bool(component.is_query_collision_enabled()),
        "simulation": bool(component.is_physics_collision_enabled()),
        "events": _flag(component, "generate_overlap_events"),
        "block": [slot for slot, response in by_slot.items() if response == 2],
        "overlap": [slot for slot, response in by_slot.items() if response == 1],
    }


def _trigger(ue, actor):
    if isinstance(actor, getattr(ue, "TriggerBox", ())):
        comp = actor.get_component_by_class(ue.BoxComponent)
        extent = comp.get_scaled_box_extent()
        shape = {"shape": "box", "half": [extent.x, extent.y, extent.z]}
    elif isinstance(actor, getattr(ue, "TriggerSphere", ())):
        comp = actor.get_component_by_class(ue.SphereComponent)
        shape = {"shape": "sphere", "radius": comp.get_scaled_sphere_radius()}
    else:
        return None
    if not comp.is_query_collision_enabled() or _flag(comp, "is_editor_only"):
        return None
    pose = comp.get_world_transform()
    p = pose.translation
    q = pose.rotation
    channels = read(ue, comp)
    # Standalone trigger volumes intentionally never receive a contact impulse.
    channels["simulation"] = False
    return {
        "name": actor.get_name(),
        "label": actor.get_actor_label(),
        "p": [p.x, p.y, p.z],
        "q": [q.x, q.y, q.z, q.w],
        "channels": channels,
        **shape,
    }


def collect(ue, components, data, warnings, actors=()):
    if getattr(ue, "CollisionChannel", None) is None:
        return
    seen = {}

    def capture(comp):
        key = comp.get_path_name()
        if key not in seen:
            seen[key] = read(ue, comp)
        return seen[key]

    for row in data["actors"]:
        component = components.get(row["name"])
        body = row.get("physics")
        if component is None or not body or "channels" in body:
            continue
        try:
            channels = capture(component)
            if channels["query"] and not channels["simulation"] and body.get("shape"):
                # The legacy extractor retains the geometry with collision=false.
                # Preserve it for traces but never turn it into a rigid contact.
                body.update(collision=True, simulate=False)
            if body.get("collision", True):
                body["channels"] = channels
        except Exception as exc:
            warnings.add(f"Skipped collision channels on {row['name']}: {exc}")

    vehicles = {v["name"]: v for v in data.get("vehicles", ())}
    for actor in actors:
        if _flag(actor, "is_editor_only_actor"):
            continue
        try:
            if vehicles and actor.get_name() in vehicles:
                comp = actor.get_component_by_class(ue.SkeletalMeshComponent)
                if comp:
                    vehicles[actor.get_name()]["channels"] = capture(comp)
            volume = _trigger(ue, actor)
            if volume is None:
                continue
            data.setdefault("trigger_volumes", []).append(volume)
            hidden = _flag(actor, "hidden")
            counts = data.get("skipped" if hidden else "unsupported", {})
            key = "hidden actor" if hidden else actor.get_class().get_name()
            if counts.get(key):
                counts[key] -= 1
                if not counts[key]:
                    del counts[key]
        except Exception as exc:
            warnings.add(f"Skipped collision settings for {actor.get_name()}: {exc}")

    if (seen or data.get("trigger_volumes")) and not getattr(
        ue, "SchwartzChannelsLibrary", None
    ):
        warnings.add(
            "Collision responses use Python-visible channels only. Enable --physics-bridges to include hidden and project channels."
        )
    if data.get("trigger_volumes"):
        warnings.add(
            "Box and sphere triggers emit overlap events. Port Blueprint event handlers separately."
        )
