"""Radial fields. Distances are metres. Forces in N, impulses in N s or m/s."""

from .chaos import flag, xyz
from .project import number, vector


def pack(field, bodies):
    if not isinstance(field, dict):
        raise ValueError("Expected a radial field object")
    name = field.get("name")
    if not isinstance(name, str) or not name.strip():
        raise ValueError("Missing radial field name")
    ignored = field.get("ignored", [])
    if not isinstance(ignored, list) or any(
        not isinstance(n, str) or n not in bodies for n in ignored
    ):
        raise ValueError(f"{name} has unresolved body references")
    masks = []
    ignored = set(ignored)
    for key, body in bodies.items():
        mask = int(flag(body, "ignore_radial_force")) + 2 * int(
            flag(body, "ignore_radial_impulse")
        )
        if mask or key in ignored:
            masks.append([key, 3 if key in ignored else mask])
    force = number(field["force"], -1e7, 1e7, "force")
    return [
        name,
        masks,
        *vector(field["center"], -1e6, 1e6),
        number(field["radius"], 0.0001, 1e6, "radius"),
        int(flag(field, "linear")),
        force if flag(field, "active", True) else 0,
        number(field["impulse"], -1e7, 1e7, "impulse"),
        int(flag(field, "velocity_change")),
    ]


def validate(fields):
    if not isinstance(fields, list) or len(fields) > 256:
        raise ValueError("Expected at most 256 radial fields")
    return fields


def attach(data, mapped, doc, issues, skipped):
    names = {row["name"]: actor["name"] for row, actor in mapped if "physics" in actor}
    bodies = {a["name"]: a["physics"] for a in doc["actors"] if "physics" in a}
    fields = {}
    for raw in validate(data["fields"]):
        try:
            if not isinstance(raw, dict) or not isinstance(
                raw.get("ignored", []), list
            ):
                raise ValueError("Invalid radial field")
            f = dict(
                name=raw.get("name"),
                center=xyz(raw.get("center"), 0.01),
                radius=number(raw.get("radius"), 0.01, 1e8, "radius") * 0.01,
                impulse=number(raw.get("impulse", 0), -1e9, 1e9, "impulse") * 0.01,
                force=number(raw.get("force", 0), -1e9, 1e9, "force") * 0.01,
                active=flag(raw, "active", True),
                linear=flag(raw, "linear"),
                velocity_change=flag(raw, "velocity_change"),
                ignored=[names[n] for n in raw.get("ignored", []) if n in names],
            )
            pack(f, bodies)
            if f["name"] in fields:
                raise ValueError("Duplicate radial field name")
            fields[f["name"]] = f
        except (ValueError, TypeError) as error:
            skipped["Invalid radial field"] += 1
            issues.append(f"Skipped radial field. {error}")
    if not fields:
        return {}
    if not bodies:
        issues.append(
            "Skipped radial fields because no collision bodies were converted."
        )
        skipped["No radial targets"] += len(fields)
        return {}
    doc["chaos"]["fields"] = list(fields.values())
    return {"radial_fields": len(fields)}


def cook(fields, bodies):
    rows = [pack(f, bodies) for f in validate(fields)]
    if not bodies or len({r[0] for r in rows}) != len(rows):
        raise ValueError("Radial fields require unique names and bodies")
    return rows
