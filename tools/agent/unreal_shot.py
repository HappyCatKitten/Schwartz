"""Convert authored UE shot components into the editable Schwartz scene and an audit."""

from collections import Counter
import math
import re

LOCAL = {"RectLight": "rect", "PointLight": "point", "SpotLight": "spot"}
LIGHTS = {*LOCAL, "DirectionalLight", "SkyLight"}
GRADES = {
    "auto_exposure_bias": ("exposure", -8, 8),
    "bloom_intensity": ("bloom", 0, 4),
    "vignette_intensity": ("vignette", 0, 1),
    "color_saturation": ("saturation", 0, 4),
    "color_contrast": ("contrast", 0.01, 4),
}


def scalar(x):
    if type(x) not in (int, float) or not math.isfinite(x):
        raise ValueError("Expected a finite scalar")
    return float(x)


def units(settings):
    # Unreal's Python binding spells the same enum as either an identifier or a repr.
    match = re.fullmatch(r"<?(?:\w+\.)?(\w+)(?:: \d+)?>?", str(settings["intensity_units"]))
    if not match:
        raise ValueError("Unrecognised local intensity units")
    return match.group(1).upper()


def candela(cls, s):
    """Axial intensity in cd. Strip the engine's cm² factor when working in metres."""
    value = scalar(s["intensity"])
    unit = units(s)
    if s.get("use_inverse_squared_falloff") is False:
        raise ValueError("Polynomial falloff has no inverse-square intensity equivalent")
    if value < 0 and unit != "EV":
        raise ValueError("Negative luminous intensity")
    if s.get("use_ies_brightness"):
        raise ValueError("Photometric profile supplies the intensity. Import the IES distribution first")
    if unit == "CANDELAS":
        return value
    if unit == "UNITLESS":
        return value * 16 / 10000
    if unit == "LUMENS":
        if cls == "SpotLight":
            outer = scalar(s["outer_cone_angle"])
            if not 1 <= outer <= 89:
                raise ValueError("Lumen conversion requires a supported cone angle of 1–89 degrees")
            return value / (2 * math.pi * (1 - math.cos(math.radians(outer))))
        return value / (math.pi if cls == "RectLight" else 4 * math.pi)
    if unit == "NITS":
        if cls == "RectLight":
            area = scalar(s["source_width"]) * scalar(s["source_height"])
        else:
            r = scalar(s["source_radius"])
            area = 4 * math.pi * r * (r + 0.5 * scalar(s["source_length"]))
        if area <= 0:
            raise ValueError("Nits need a positive emitter area")
        return value * area / 10000
    raise ValueError(f"{unit} requires a source photometric calibration")


def linear_rgb(color):
    def decode(byte):
        c = scalar(byte) / 255
        if not 0 <= c <= 1:
            raise ValueError("Expected an 8-bit Unreal light colour")
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    if len(color) not in (3, 4):
        raise ValueError("Expected RGB or RGBA")
    return [decode(c) for c in color[:3]]


def light_basis(q):
    from tools.surface_cook import rotation

    # Source width, height and emission are local +Y, +Z and +X. Schwartz emits along -Z.
    basis = rotation(q)[:, [2, 1, 0]]
    basis[:, 2] *= -1
    return basis


def bounded(row, name, value, lo, hi):
    val = scalar(value)
    limited = max(lo, min(hi, val))
    if val != limited:
        row["exceptions"][name] = f"Clamped {val:g} to {limited:g} for the runtime"
    return limited


def local(row):
    from tools.surface_cook import degrees, point

    cls, cfg = row["cls"], row["settings"]
    cd = candela(cls, cfg)
    scale = [1, 1, 1]
    mapping, exceptions = row["mapped"], row["exceptions"]
    if cls == "RectLight":
        for i, key in enumerate(("source_width", "source_height")):
            scale[i] = bounded(row, key, scalar(cfg[key]) / 100, 0.005, 1000)
            mapping[key] = "scale." + "xy"[i] + " (m)"
        exceptions["emitter"] = "One-sided panel. The runtime and optional static bake use different area integrals"
    elif cls == "SpotLight":
        scale[0] = bounded(row, "outer_cone_angle", cfg["outer_cone_angle"], 1, 89)
        mapping["outer_cone_angle"] = "scale.x (degrees)"
        exceptions["inner_cone_angle"] = "Runtime smoothstep spans 72% of the outer cone in cosine space"
    cast = cfg["cast_shadows"]
    if type(cast) is not bool:
        raise ValueError("Invalid shadow flag")
    actor = dict(
        asset="light",
        at=point(row["p"]).tolist(), rotation=degrees(light_basis(row["q"])).tolist(), scale=scale,
        color=[math.sqrt(c) for c in linear_rgb(cfg["light_color"])],
        glow=cd, range=bounded(row, "attenuation_radius", scalar(cfg["attenuation_radius"]) / 100, 0.05, 500),
        light=dict(shape=LOCAL[cls], castShadows=cast),
    )
    row["candela"] = cd
    mapping.update(p="at (m)", q="rotation (degrees)", light_color="color (sqrt linear RGB)",
                   attenuation_radius="range (m)", intensity="glow", intensity_units="candela before gain",
                   cast_shadows="light.castShadows")
    exceptions["falloff"] = "Range envelope with softened near-field inverse square"
    if cast:
        exceptions["cast_shadows"] = (
            "Rect shadow atlas covers up to 16 panels with a limited field of view"
            if cls == "RectLight" else "Point and spot visibility is available in static bakes only"
        )
    return actor


def environment(row):
    cfg = row["settings"]
    cls = row["cls"]
    mapping, exceptions = row["mapped"], row["exceptions"]
    if cls == "ExponentialHeightFog":
        # At a horizontal ray, the base-2 height integral contributes ln(2), then
        # converting base-2 transmittance to exp() contributes another ln(2).
        falloff = scalar(cfg["fog_height_falloff"])
        density = scalar(cfg["fog_density"])
        if density < 0 or falloff < 0:
            raise ValueError("Negative fog density or falloff")
        at_zero = 0.1 * math.log(2) ** 2 * density * 2 ** (scalar(row["p"][2]) * falloff / 1000)
        height = 10 / (math.log(2) * falloff) if falloff else 100000
        mapping.update(p="fog reference at y=0", fog_density="fog (1/m)", fog_height_falloff="fogHeight (m)")
        exceptions["fog"] = "First layer at y=0. Near-camera fade, column approximation and sky colour differ"
        return dict(fog=bounded(row, "fog_density", at_zero, 0, 100),
                    fogHeight=bounded(row, "fog_height_falloff", height, 2, 100000))
    intensity = scalar(cfg["intensity"])
    if intensity < 0:
        raise ValueError("Negative intensity")
    rgb = linear_rgb(cfg["light_color"])
    if cls == "SkyLight":
        mapping.update(intensity="ambient", light_color="skyTint (linear RGB)")
        exceptions["capture"] = "Schwartz environment tint only. No source cubemap, recapture or sky occlusion"
        return dict(ambient=intensity, skyTint=rgb)
    x, y, z = light_basis(row["q"])[:, 2]
    el = math.degrees(math.atan2(y, math.hypot(x, z)))
    if y < 0.095:
        exceptions["elevation"] = "Runtime attenuates direct sun near and below the horizon"
    mapping.update(q="azimuth, elevation (towards sun)", intensity="power (lux before gain)",
                   light_color="sunTint (linear RGB)", cast_shadows="sunShadows")
    if type(cfg["cast_shadows"]) is not bool:
        raise ValueError("Invalid sun shadow flag")
    return dict(power=intensity, sunTint=rgb, sunShadows=cfg["cast_shadows"],
                azimuth=math.degrees(math.atan2(x, -z)), elevation=el)


def grade(row, key, val):
    field, lo, hi = GRADES[key]
    if field in ("contrast", "saturation"):
        x, y, z, w = map(scalar, val)
        if x != y or x != z:
            raise ValueError("Per-channel grading needs a LUT")
        val = x * w
    return field, bounded(row, key, val, lo, hi)


def volumes(entries, camera, lights):
    """Resolve unbound full-weight volumes, then the active camera. Preserve all losers."""
    active = []
    for row in entries:
        cfg = row["settings"]
        is_camera = row["cls"] == "CameraPostProcess"
        try:
            if is_camera:
                if row["actor"] != camera:
                    raise ValueError("Camera is not selected")
                weight = scalar(cfg["post_process_blend_weight"])
                priority = 0
            else:
                if not cfg.get("unbound"):
                    raise ValueError("Bounded volume needs brush coverage and camera-dependent blending")
                weight = scalar(cfg["blend_weight"])
                priority = scalar(cfg["priority"])
            if weight != 1:
                raise ValueError("Only full-weight grade overrides map to global controls")
            active.append((is_camera, priority, row["path"], row))
        except (KeyError, ValueError) as exc:
            row["exceptions"]["component"] = str(exc)
    applied = {}
    for is_camera, priority, _, row in sorted(active):
        for key, value in row.get("overrides", {}).items():
            if key not in GRADES:
                row["exceptions"][key] = "No matching runtime post-process control"
                continue
            try:
                field, number = grade(row, key, value)
            except (TypeError, ValueError) as exc:
                row["exceptions"][key] = str(exc)
                continue
            if key in applied:
                old = applied[key]
                old["mapped"].pop(key)
                old["exceptions"][key] = "Superseded by " + row["path"]
            row["mapped"][key] = field
            row["exceptions"]["grading"] = (
                "Global scalar approximation, fixed exposure bias. No adaptation, local blend or UE tone curve"
            )
            if any(i == is_camera and p == priority and x is not row and key in x.get("overrides", {})
                   for i, p, _, x in active):
                row["exceptions"]["priority"] = "Equal priorities resolved by source path"
            lights[field] = number
            applied[key] = row
    return applied


def convert(shot, camera=None, weather=False):
    """Return editable lighting, linked local actors and a loss-aware, source-relative manifest."""
    if shot.get("version") != 1 or not isinstance(shot.get("components"), list):
        raise ValueError("Invalid Unreal shot manifest")
    entries, seen, local_actors, post, chosen = [], set(), [], [], {}
    settings = dict(power=0, ambient=0, fog=0, exposure=0, bloom=0, contrast=1, saturation=1, vignette=0)
    for source in sorted(shot["components"], key=lambda item: item["path"]):
        if not source["path"] or source["path"] in seen:
            raise ValueError("Duplicate or missing Unreal shot component path")
        seen.add(source["path"])
        row = dict(source, mapped={}, exceptions={})
        entries.append(row)
        kind, exceptions = row["cls"], row["exceptions"]
        try:
            if source.get("error"):
                raise ValueError(source["error"])
            if not row["visible"]:
                row["status"] = "disabled"
                raise ValueError("Hidden, disabled or does not affect the world")
            if kind in ("PostProcessVolume", "CameraPostProcess") and not row.get("overrides"):
                row["status"] = "inactive"
                exceptions["component"] = "No active overrides"
                continue
            if weather and kind not in LOCAL:
                row["status"] = "overridden"
                raise ValueError("OceanResearch's animated weather controls the environment and grade")
            if kind in LOCAL:
                actor = local(row)
                from .project import validate_actor
                validate_actor(dict(actor, name="source", glow=min(actor["glow"], 250)))
                local_actors.append((row, actor))
            elif kind in ("DirectionalLight", "SkyLight", "ExponentialHeightFog"):
                if kind in chosen:
                    raise ValueError("Only one global source available. Using " + chosen[kind]["path"])
                settings.update(environment(row))
                chosen[kind] = row
            elif kind in ("PostProcessVolume", "CameraPostProcess"):
                post.append(row)
            else:
                raise ValueError(f"{kind} has no matching scene adapter. Source properties retained")
        except (KeyError, ValueError, TypeError, OverflowError, IndexError) as exc:
            row["mapped"].clear()
            exceptions["component"] = f"{kind} — {exc}"
    overrides = volumes(post, camera, settings)
    if len(local_actors) > 32:
        ordered = sorted(local_actors, key=lambda pair: -pair[1]["glow"])
        for row, _ in ordered[32:]:
            row["mapped"].clear()
            row["exceptions"]["component"] = "32 light scene limit. Prioritised descending peak candela then path"
        local_actors = sorted(ordered[:32], key=lambda pair: pair[0]["path"])

    # One scene-wide gain avoids clipping bright lights individually. This preserves
    # their ratios. Expose the compensation because emissive textures are not scaled.
    scale = max(1, settings["power"] / 100, settings["ambient"] / 16,
                *(actor["glow"] / 250 for _, actor in local_actors))
    notes = []
    if not weather:
        settings["power"] /= scale
        settings["ambient"] /= scale
        ev = settings["exposure"] + math.log2(scale)
        settings["exposure"] = min(8, ev)
        if ev > 8:
            notes.append(f"Exposure limited to +8 EV. Requested {ev:g} EV including light compensation")
            if "auto_exposure_bias" in overrides:
                overrides["auto_exposure_bias"]["exceptions"]["auto_exposure_bias"] = notes[-1]
    if scale != 1:
        notes.append(f"Divided direct lights and ambient by {scale:g}. Emissive textures keep authored values")
        if weather:
            notes.append("Animated weather owns exposure. Unable to compensate local light gain")
    if not weather and not any(r["cls"] in LIGHTS or r["cls"] == "OtherLight" for r in entries):
        settings.pop("power")
        settings.pop("ambient")
        notes.append("No authored lights found. Retained the toolkit preview sun and ambient levels")
    for row, actor in local_actors:
        actor["glow"] = min(250, actor["glow"] / scale)
        if actor["glow"] < 0.0002:
            row["exceptions"]["intensity"] = "Below the runtime minimum light-selection weight"
    if not settings.get("sunShadows", True) and any(a["light"]["shape"] == "rect" for _, a in local_actors):
        chosen["DirectionalLight"]["exceptions"]["cast_shadows"] = (
            "Rectangular lights require the shared shadow module. Sun shadows remain enabled"
        )
    for row in entries:
        exc, mapping = row["exceptions"], row["mapped"]
        if row.get("warnings"):
            exc["collector"] = ". ".join(row["warnings"])
        for key in row.get("overrides", {}):
            if key not in mapping:
                exc.setdefault(key, exc.get("component", "No matching override"))
        retained = sorted(set(row.get("settings", {})) - mapping.keys() - exc.keys())
        if retained:
            row["sourceOnly"] = retained
        if row["cls"] in LIGHTS and row.get("settings", {}).get("use_temperature"):
            exc["temperature"] = "Kelvin modulation unavailable. Used the light colour alone"
        if row["mapped"] and row["cls"] in LIGHTS:
            cfg = row["settings"]
            if cfg.get("cast_shadows") and any(cfg.get(k) is False for k in ("cast_static_shadows", "cast_dynamic_shadows")):
                exc["shadowModes"] = "The single master shadow switch cannot separate static and movable casters"
        if "status" not in row:
            row["status"] = ("partial" if exc or retained else "mapped") if mapping else "unsupported"
    # Keep package references and usage sites in the local conversion report. Never
    # infer redistribution permission from the fact that an object loaded successfully.
    dependencies = {}
    for row in entries:
        for field in ("settings", "overrides"):
            for key, value in row.get(field, {}).items():
                links = [item.get("object") for item in value] if key == "weighted_blendables" else [value]
                for link in links:
                    if isinstance(link, str) and link.startswith("/"):
                        dependencies.setdefault(link, []).append(dict(component=row["path"], field=key))
    audit = dict(version=1, source=shot["source"], components=entries, lightGain=1 / scale, assets=dependencies,
                 counts=dict(Counter(r["status"] for r in entries)), notes=notes)
    return ({} if weather else settings), local_actors, audit


def attach(data, doc, rows, camera, issues, skipped, unsupported, used, unique):
    """Link audit targets to editable scene actors without duplicating ordinary export rows."""
    source = data["shot"]
    if source["source"].get("map") != data["source"]["map"]:
        raise ValueError("Shot belongs to a different Unreal map")
    indexed = {(r["actor"], r.get("component")) for r in source["components"]}
    for actor in data["actors"]:
        if actor["cls"] in LIGHTS and actor.get("visible", True):
            identity = (actor.get("actor", actor["name"]), actor.get("component"))
            if identity not in indexed:
                raise ValueError(f"Unaccounted light in shot manifest: {identity}")
    lights, lamps, audit = convert(source, camera, "ocean" in data)
    if lights:
        doc["lighting"].update(lights)
    doc["unreal"]["shot"] = audit
    for row, actor in lamps:
        key = unique(row.get("label") or row["actor"], used)
        row["target"] = actor["name"] = key
        doc["actors"].append(actor)
        rows.append(dict(name=key, label=row.get("label") or row["actor"], cls=row["cls"],
                         asset="light", at=actor["at"], source=row["actor"]))
    issues.extend(audit["notes"])
    for row in audit["components"]:
        cls = row["cls"]
        if row["mapped"] and cls in ("ExponentialHeightFog", "PostProcessVolume") and unsupported.get(cls):
            unsupported[cls] -= 1
            if not unsupported[cls]:
                del unsupported[cls]
        if (cls in LIGHTS or cls == "OtherLight") and row["status"] == "unsupported":
            skipped["Unmapped shot light"] += 1
        if row["exceptions"].get("collector"):
            issues.append(row["path"] + " — " + row["exceptions"]["collector"])
    if any(audit["counts"].get(key) for key in ("partial", "unsupported", "overridden")):
        issues.append("The shot audit lists approximate mappings, omitted components and source-only properties.")
    return len(lamps), any(r["mapped"] and r["cls"] == "DirectionalLight" for r in audit["components"])


def flags(actor):
    cfg = actor["light"]
    if actor["asset"] != "light" or cfg.get("shape") not in LOCAL.values() or type(cfg.get("castShadows")) is not bool:
        raise ValueError("Expected a light actor, a valid shape and a boolean shadow switch")
    return {"rect": 512, "spot": 256, "point": 0}[cfg["shape"]] | (0 if cfg["castShadows"] else 4)


def configure(world, pack, doc):
    """Emit validated runtime settings only. Keep source records in the editable project."""
    from .project import vector

    cfg = doc["lighting"]
    tints = dict(sun=cfg.get("sunTint", [1] * 3), sky=cfg.get("skyTint", [1] * 3))
    for label, rgb in tints.items():
        vector(rgb, 0, 16, label)
    shadows = cfg.get("sunShadows", True)
    if type(shadows) is not bool:
        raise ValueError("Invalid directional shadow switch")
    world.settings[29] = 0  # no second warmth tint on linear source colours
    pack["shot"] = dict(illumination=tints, sunShadows=shadows)
