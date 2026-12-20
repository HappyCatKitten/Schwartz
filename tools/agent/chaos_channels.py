"""Translate resolved Unreal object channels into lossless 64-bit filter masks."""

from .chaos import flag, xyz
from .project import name, number, vector


def _slot(channel):
    if type(channel) is not int or not 0 <= channel < 64:
        raise ValueError("Object and trace channel IDs must be integers from 0 to 63")
    return channel


def _mask(slots):
    if not isinstance(slots, list) or len(slots) > 64:
        raise ValueError("Expected up to 64 collision channels")
    bits = 0
    for slot in slots:
        bit = 1 << _slot(slot)
        if bits & bit:
            raise ValueError("Duplicate collision channel")
        bits |= bit
    return bits


def _words(bits):
    # The WebAssembly bridge uses 32-bit floats. Four unsigned 16-bit words
    # preserve every bit, including both halves of bit 63.
    return [(bits >> shift) & 0xFFFF for shift in range(0, 64, 16)]


def _filter(settings):
    if not isinstance(settings, dict):
        raise ValueError("Expected a collision profile")
    block = _mask(settings.get("block", []))
    overlap = _mask(settings.get("overlap", []))
    if block & overlap:
        raise ValueError("A channel cannot both block and overlap")
    flags = (
        int(flag(settings, "query", True))
        | int(flag(settings, "simulation", True)) << 1
        | int(flag(settings, "events")) << 2
    )
    return [_slot(settings.get("object")), flags, *_words(block), *_words(overlap)]


def _pairs(pairs):
    if not isinstance(pairs, list) or len(pairs) > 65536:
        raise ValueError("Expected up to 65536 excluded collision pairs")
    for pair in pairs:
        if (
            not isinstance(pair, list)
            or len(pair) != 2
            or not all(isinstance(s, str) and s for s in pair)
        ):
            raise ValueError("Expected a pair of named collision bodies")
        yield pair


def _volume(volume):
    if not isinstance(volume, dict):
        raise ValueError("Expected a trigger volume")
    key = name(volume.get("name"))
    if volume.get("shape") == "sphere":
        size = [2, *([number(volume.get("radius"), 0.0001, 1e6, "trigger radius")] * 3)]
    elif volume.get("shape") == "box":
        size = [1, *vector(volume.get("half"), 0.0001, 1e6, "trigger half extents")]
    else:
        raise ValueError("Expected a box or sphere trigger")
    return [
        key,
        *vector(volume.get("at"), -1e6, 1e6),
        *vector(volume.get("rotation"), -360, 360),
        *size,
    ]


def cook(config, bodies):
    if not isinstance(config, dict) or not isinstance(config.get("filters"), dict):
        raise ValueError("Expected collision channels and named filters")
    filters = config["filters"]
    volumes = config.get("volumes", [])
    if not isinstance(volumes, list) or len(volumes) > 4096 or len(filters) > 8192:
        raise ValueError("Exceeded 4096 trigger volumes or 8192 collision filters")
    known = set(bodies)
    triggers = []
    for desc in volumes:
        row = _volume(desc)
        key = row[0]
        if key in known or key not in filters or _filter(filters[key])[1] & 3 != 1:
            raise ValueError(f"{key} must have a unique query-only filter")
        known.add(key)
        triggers.append(row)
    result = []
    for key, settings in filters.items():
        if key not in known:
            raise ValueError(f"Unknown collision body {key}")
        result.append([key, *_filter(settings)])
    excluded = set()
    for a, b in _pairs(config.get("excluded", [])):
        if a == b or a not in known or b not in known:
            raise ValueError(f"Unresolved collision exclusion {a}, {b}")
        excluded.add(tuple(sorted((a, b))))
    groups = config.get("actor_groups", [])
    if not isinstance(groups, list) or len(groups) > 2048:
        raise ValueError("Invalid overlap actor groups")
    members = set()
    for group in groups:
        if not isinstance(group, list) or not 2 <= len(group) <= 4096:
            raise ValueError("Expected a group of named mesh components")
        for key in group:
            if not isinstance(key, str) or key not in bodies or key in members:
                raise ValueError(f"Unknown or repeated overlap component {key}")
            members.add(key)
    return {
        **({"actor_groups": groups} if groups else {}),
        "filters": result,
        "excluded": [list(pair) for pair in sorted(excluded)],
        "volumes": triggers,
    }


def attach(data, doc, rows, issues, skipped):
    if "ocean" in data:
        return {}
    # Only physics rows qualify. Vehicle render parts share their chassis source.
    names = {}
    for row in rows:
        if "physics" in row:
            key = row["source"]
            names[key] = row["name"] if key not in names else None
    profiles = {}
    for record in data.get("actors", []):
        raw = record.get("physics", {})
        if isinstance(raw, dict) and "channels" in raw:
            profiles[record["name"]] = raw["channels"]
    for car in data.get("vehicles", []):
        if "channels" in car:
            profiles[car["name"]] = car["channels"]
    filters = {}
    for source, settings in profiles.items():
        key = names.get(source)
        if not key:
            continue
        try:
            _filter(settings)
        except (ValueError, TypeError) as err:
            # Failing closed avoids turning a query-only trigger into a blocking wall.
            raise ValueError(f"Invalid collision profile for {key}. {err}") from err
        filters[key] = settings
    excluded = []
    for a, b in _pairs(data.get("excluded_pairs", [])):
        left, right = names.get(a), names.get(b)
        if not left or not right or left == right:
            skipped["Unresolved collision exclusion"] += 1
            issues.append(
                f"Skipped collision exclusion for {a} and {b}. Check body names."
            )
            continue
        excluded.append([left, right])
    raw_volumes = data.get("trigger_volumes", [])
    if not isinstance(raw_volumes, list) or len(raw_volumes) > 4096:
        raise ValueError("Expected up to 4096 trigger volumes")
    volumes = []
    if raw_volumes:
        # A Blueprint's own mesh components must not trip its sensor.
        components = {}
        for record in data.get("actors", []):
            owner = record.get("actor")
            body = names.get(record.get("name"))
            if owner and body:
                components.setdefault(owner, []).append(body)

        from tools.surface_cook import degrees, rotation

        from .unreal import unique

        used = {row["name"].casefold() for row in rows}
        for raw in raw_volumes:
            if not isinstance(raw, dict) or not raw.get("name"):
                raise ValueError("Missing trigger name")
            key = unique(raw.get("label") or raw["name"], used)
            q = raw.get("q", [0, 0, 0, 1])
            if not isinstance(q, list) or len(q) != 4:
                raise ValueError("Invalid trigger orientation")
            angles = degrees(
                rotation([number(x, -1, 1, "quaternion") for x in q])
            ).tolist()
            volume = {
                "name": key,
                "shape": raw.get("shape"),
                "at": xyz(raw.get("p"), 0.01),
                "rotation": angles,
            }
            if volume["shape"] == "box":
                volume["half"] = xyz(raw.get("half"), 0.01)
            else:
                volume["radius"] = (
                    number(raw.get("radius"), 0.01, 1e8, "trigger radius") * 0.01
                )
            _volume(volume)
            volumes.append(volume)
            if raw.get("actor"):
                excluded.extend([key, body] for body in components.get(raw["actor"], ()))
            filters[key] = raw.get("channels")
    if not (filters or excluded):
        return {}
    config = {"filters": filters, "excluded": excluded, "volumes": volumes}
    packet = cook(
        config, {a["name"]: a["physics"] for a in doc["actors"] if "physics" in a}
    )
    gravity = number(data.get("gravity_z", -980), -1e5, 1e5, "gravity_z") * -0.01
    doc.setdefault("chaos", {"gravity": gravity, "joints": []})["channels"] = config
    return {
        "channel_filters": len(filters),
        "excluded_pairs": len(packet["excluded"]),
        "trigger_volumes": len(volumes),
    }
