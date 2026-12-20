"""Cook an Unreal Character into the grounded first-person controller."""

import math

from .chaos import xyz
from .project import number, vector


def validate(spec):
    if not isinstance(spec, dict):
        raise ValueError("Expected walking character settings")
    radius = number(spec.get("radius"), 0.01, 100, "capsule radius")
    spec_keys = {}
    if "keys" in spec:
        from .unreal_gameplay import KEYS

        keys = spec["keys"]
        if (
            not isinstance(keys, dict)
            or not all(
                code in KEYS.values() and isinstance(role, str)
                for code, role in keys.items()
            )
            or set(keys.values()) != {"left", "right", "forward", "back", "jump"}
        ):
            raise ValueError("Invalid walking keyboard bindings")
        spec_keys["keys"] = dict(keys)
    return dict(
        **spec_keys,
        feet=vector(spec.get("feet"), -1e6, 1e6, "spawn feet"),
        yaw=number(spec.get("yaw"), -360, 360, "spawn yaw"),
        eye_height=number(spec.get("eye_height"), 0.01, 200, "eye height"),
        radius=radius,
        half_height=number(
            spec.get("half_height"),
            radius,
            min(100, radius * 20),
            "capsule half height",
        ),
        walk_speed=number(spec.get("walk_speed"), 0, 100, "walk speed"),
        jump_speed=number(spec.get("jump_speed"), 0, 100, "jump speed"),
        gravity_scale=number(
            spec.get("gravity_scale"), 0, 100, "character gravity scale"
        ),
        max_step=number(spec.get("max_step"), 0, 100, "step height"),
        walkable_floor_z=number(
            spec.get("walkable_floor_z"), 0, 1, "walkable floor normal"
        ),
    )


def convert(raw):
    if not isinstance(raw, dict):
        raise ValueError("Invalid character defaults")

    def metres(key):
        return number(raw.get(key), -1e6, 1e6, key) * 0.01

    # Start location is the capsule centre. Schwartz uses feet and -Z forward.
    feet = xyz(raw.get("p"), 0.01)
    half = metres("half_height")
    feet[1] -= half
    return validate(
        dict(
            feet=feet,
            yaw=math.remainder(number(raw.get("yaw"), -1e8, 1e8, "yaw") + 90, 360),
            eye_height=half + metres("base_eye_height"),
            radius=metres("radius"),
            half_height=half,
            walk_speed=metres("max_walk_speed"),
            jump_speed=metres("jump_z_velocity"),
            gravity_scale=raw.get("gravity_scale"),
            max_step=metres("max_step_height"),
            walkable_floor_z=raw.get("walkable_floor_z"),
        )
    )


def _supports_walking(doc):
    profile = doc.get("chaos", {})
    if profile.get("heightfield"):
        return True
    filters = profile.get("channels", {}).get("filters", {})
    for actor in doc["actors"]:
        if "physics" not in actor:
            continue
        filt = filters.get(actor["name"])
        # Match the motor's query against the Pawn channel. Query-only
        # triggers and overlap volumes cannot serve as walking surfaces.
        if filt is None or (filt.get("query", True) and 2 in filt.get("block", [])):
            return True
    return False


def attach(data, doc, issues, selected=None):
    info = data.get("startup")
    if not isinstance(info, dict) or info.get("status") not in (
        "placed_character",
        "spawned_character",
    ):
        return {}
    try:
        spec = convert(info.get("character"))
    except ValueError as exc:
        issues.append(f"Skipped walking character. {exc}")
        return {}
    if not _supports_walking(doc):
        issues.append(
            "Skipped walking character because no surfaces block the Pawn channel."
        )
        return {}
    spawn = next((a for a in doc["actors"] if a["asset"] == "spawn"), None)
    if spawn is None:
        from .unreal import unique

        spawn = dict(
            name=unique(
                "CharacterStart", {a["name"].casefold() for a in doc["actors"]}
            ),
            asset="spawn",
        )
        doc["actors"].append(spawn)
    spawn.setdefault("at", [])[:] = spec["feet"]
    spawn["rotation"] = [0, -spec["yaw"], 0]
    if "keyboard" in info:
        try:
            from .unreal_gameplay import KEYS

            mappings = info["keyboard"]["mappings"]
            if not isinstance(mappings, dict):
                raise ValueError("Expected a mapping table")
            keys = {KEYS[key]: row["role"] for key, row in mappings.items()}
            spec = validate(dict(spec, keys=keys))
        except (ValueError, KeyError, TypeError):
            issues.append(
                "Invalid character key bindings. Using default walking controls."
            )
    doc["character"] = spec
    if not selected:
        x, y, z = spec["feet"]
        y += spec["eye_height"]
        angle = math.radians(spec["yaw"])
        doc["camera"] = dict(
            position=[x, y, z],
            target=[x + 6 * math.sin(angle), y, z - 6 * math.cos(angle)],
            fov=68,
        )
    return {
        "characters": 1,
        **({"character_keys": len(spec["keys"])} if "keys" in spec else {}),
    }


def cook(character, world):
    spec = validate(character)
    world.settings[25:28] = [spec["walk_speed"], spec["jump_speed"], 0.0]
    return spec
