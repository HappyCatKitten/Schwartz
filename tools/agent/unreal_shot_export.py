"""Read the authored rig with Unreal Python. Safe to load through runpy outside the editor."""

import hashlib
import math
from pathlib import Path
import re


LIGHT = """intensity intensity_units light_color cast_shadows cast_dynamic_shadows cast_static_shadows
    mobility affects_world use_temperature temperature indirect_lighting_intensity volumetric_scattering_intensity
    specular_scale diffuse_scale light_function_material ies_texture use_ies_brightness ies_brightness_scale
    shadow_bias contact_shadow_length lighting_channels"""
LOCAL = """attenuation_radius source_radius soft_source_radius source_length use_inverse_squared_falloff
    light_falloff_exponent inverse_exposure_blend"""
FIELDS = {
    "PointLight": LIGHT + " " + LOCAL,
    "SpotLight": LIGHT + " " + LOCAL + " inner_cone_angle outer_cone_angle",
    "RectLight": LIGHT + """ attenuation_radius source_width source_height source_texture
        barn_door_angle barn_door_length light_requires_broken_ev_math""",
    "DirectionalLight": LIGHT + """ light_source_angle light_source_soft_angle atmosphere_sun_light
        atmosphere_sun_light_index dynamic_shadow_distance_movable_light""",
    "SkyLight": LIGHT + """ source_type cubemap source_cubemap_angle sky_distance_threshold
        real_time_capture lower_hemisphere_is_black lower_hemisphere_color occlusion_max_distance""",
    "ExponentialHeightFog": """fog_density fog_height_falloff fog_inscattering_luminance
        fog_max_opacity start_distance fog_cutoff_distance second_fog_data volumetric_fog
        volumetric_fog_scattering_distribution volumetric_fog_albedo volumetric_fog_extinction_scale
        volumetric_fog_distance directional_inscattering_exponent directional_inscattering_start_distance
        directional_inscattering_luminance inscattering_color_cubemap""",
    "SkyAtmosphere": """bottom_radius atmosphere_height ground_albedo multi_scattering_factor
        rayleigh_scattering_scale rayleigh_scattering rayleigh_exponential_distribution
        mie_scattering_scale mie_scattering mie_anisotropy mie_absorption_scale mie_absorption
        mie_exponential_distribution other_absorption_scale other_absorption sky_luminance_factor
        aerial_perspective_view_distance_scale aerial_perspective_start_depth height_fog_contribution""",
    "VolumetricCloud": "layer_bottom_altitude layer_height material tracing_start_max_distance",
    "LocalFogVolume": "radial_fog_extinction height_fog_extinction height_fog_falloff height_fog_offset",
    "ReflectionCapture": "influence_radius brightness source_type cubemap source_cubemap_angle",
    "PostProcessVolume": "enabled unbound priority blend_radius blend_weight",
}
# Probe common controls even when a particular Python binding omits properties from dir().
CONTROLS = """auto_exposure_bias auto_exposure_method auto_exposure_min_brightness
    auto_exposure_max_brightness auto_exposure_apply_physical_camera_exposure bloom_intensity
    bloom_threshold vignette_intensity color_saturation color_contrast color_gain color_offset
    color_gamma white_temp white_tint color_grading_lut film_slope film_toe film_shoulder
    film_black_clip film_white_clip motion_blur_amount depth_of_field_fstop
    dynamic_global_illumination_method reflection_method ambient_occlusion_intensity"""
MISSING = object()


def prop(obj, key, default=None):
    try:
        return obj.get_editor_property(key)
    except Exception:
        try:
            return getattr(obj, key, default)
        except Exception:
            return default


def xyz(v):
    return [float(v.x), float(v.y), float(v.z)]


def value(v):
    """Keep the Unreal value, including object paths, without Python proxy addresses."""
    if v is None or isinstance(v, (str, bool, int)):
        return v
    if isinstance(v, float):
        return v if math.isfinite(v) else {"unreadable": "non-finite"}
    if hasattr(v, "get_path_name"):
        return v.get_path_name()
    for keys in ("rgba", "xyzw", "xyz", "xy"):
        if all(hasattr(v, k) for k in keys):
            return [value(getattr(v, k)) for k in keys]
    if isinstance(v, (list, tuple)):
        return [value(item) for item in v]
    if hasattr(v, "export_text"):
        return v.export_text()
    return re.sub(r" \(0x[0-9A-Fa-f]+\)", "", str(v))


def settings(obj, names):
    return {k: value(v) for k in names.split() if (v := prop(obj, k, MISSING)) is not MISSING}


def post_process(struct):
    """Read enabled override bits, not the many default values in FPostProcessSettings."""
    if struct is None:
        return {}, ["Post-process settings were unavailable"]
    names = {name[9:] for name in dir(struct) if name.startswith("override_")}
    warnings = []
    # Some editor versions only expose properties via get_editor_property.
    raw = ""
    if hasattr(struct, "export_text"):
        try:
            raw = struct.export_text()
        except Exception:
            pass
    if not names and "bOverride_" not in raw:
        warnings.append("Override enumeration unavailable. Only explicitly probed controls were read")
    keys = names | set(CONTROLS.split())
    overrides = {}
    for key in sorted(keys):
        flag = prop(struct, "override_" + key, MISSING)
        if flag is MISSING:
            if key in names:
                warnings.append("Could not read override_" + key)
        elif flag:
            val = prop(struct, key, MISSING)
            overrides[key] = value(val) if val is not MISSING else {"unreadable": key}
    # Keep any active native flags missed by the binding under their original names.
    normalized = {k.replace("_", "").lower() for k in overrides}
    for key in re.findall(r"\bbOverride_(\w+)\s*=\s*(?:True|1)\b", raw, flags=re.I):
        if key.lower() not in normalized:
            val = prop(struct, key, MISSING)
            overrides[key] = value(val) if val is not MISSING else {"unreadable": key}
    blendables = prop(prop(struct, "weighted_blendables"), "array", ())
    if blendables:
        overrides["weighted_blendables"] = [settings(entry, "weight object") for entry in blendables]
    return overrides, warnings


def map_provenance(source, api):
    """Hash a local map package when available. Never record the checkout location."""
    package = source["map"]
    result = dict(project=Path(source["project"]).name, map=package, engine=source.get("engine"),
                  rights="Unverified. Confirm redistribution rights before publication.")
    if package.startswith("/Game/") and ".." not in package:
        try:
            root = Path(api.Paths.convert_relative_path_to_full(api.Paths.project_content_dir())).resolve()
            path = root.joinpath(package[6:] + ".umap").resolve()
            if path.is_relative_to(root) and path.is_file():
                digest = hashlib.sha256()
                with path.open("rb") as file:
                    for part in iter(lambda: file.read(1 << 20), b""):
                        digest.update(part)
                result["mapSha256"] = digest.hexdigest()
        except (AttributeError, OSError):
            pass
    return result


def collect(actors, source, api=None):
    """Visit components, including those owned by Blueprint actors, once in stable order."""
    if api is None:
        import unreal as api
    # Spot lights derive from point lights. Match subclasses first.
    kinds = [(getattr(api, kind + "Component", None), kind)
             for kind in ("SpotLight", "RectLight", "PointLight", "DirectionalLight", "SkyLight",
                          "ExponentialHeightFog", "SkyAtmosphere", "VolumetricCloud", "LocalFogVolume",
                          "ReflectionCapture")]
    kinds.extend([(getattr(api, "LightComponentBase", None), "OtherLight"),
                  (getattr(api, "PostProcessComponent", None), "PostProcessVolume"),
                  (getattr(api, "CameraComponent", None), "CameraPostProcess")])
    entries = []
    for actor in sorted(actors, key=lambda a: a.get_path_name()):
        if prop(actor, "is_editor_only_actor", False):
            continue
        targets = []
        if isinstance(actor, getattr(api, "PostProcessVolume", ())):
            targets.append((actor, "PostProcessVolume"))
        for component in actor.get_components_by_class(api.SceneComponent):
            kind = next((name for t, name in kinds if t and isinstance(component, t)), None)
            if kind and not prop(component, "is_editor_only", False):
                targets.append((component, kind))
        for obj, kind in targets:
            entry = dict(path=obj.get_path_name(), actor=actor.get_name(), label=actor.get_actor_label(),
                         component=None if obj is actor else obj.get_name(), cls=kind,
                         sourceClass=obj.get_class().get_name())
            try:
                transform = obj.get_actor_transform() if obj is actor else obj.get_world_transform()
                q = transform.rotation
                p, rotation, scale = xyz(transform.translation), [*xyz(q), float(q.w)], xyz(transform.scale3d)
                if not all(math.isfinite(x) for x in p + rotation + scale):
                    raise ValueError("Non-finite transform")
                entry.update(p=p, q=rotation, s=scale)
                if kind in ("PostProcessVolume", "CameraPostProcess"):
                    camera = kind == "CameraPostProcess"
                    config = settings(obj, "post_process_blend_weight" if camera else FIELDS[kind])
                    overrides, warnings = post_process(prop(obj, "post_process_settings" if camera else "settings"))
                    entry.update(settings=config, overrides=overrides, warnings=warnings,
                                 visible=bool(config.get("enabled", True)))
                else:
                    config = settings(obj, FIELDS.get(kind, LIGHT))
                    hidden = (prop(actor, "hidden", False) or not prop(obj, "visible", True)
                              or prop(obj, "hidden_in_game", False)
                              or prop(obj, "visible_in_scene_capture_only", False))
                    entry.update(settings=config, visible=not hidden and bool(config.get("affects_world", True)))
            except Exception as exc:
                entry.update(visible=False, error="Could not read component " + type(exc).__name__)
            entries.append(entry)
    return dict(version=1, source=map_provenance(source, api),
                components=sorted(entries, key=lambda e: e["path"]))
