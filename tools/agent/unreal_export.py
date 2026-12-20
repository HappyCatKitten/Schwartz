"""Run inside UnrealEditor-Cmd -run=pythonscript -nullrhi.

SCHWARTZ_MAP is a UE level package. SCHWARTZ_EXPORT is a fresh staging directory.
Actor transforms stay in UE world space (centimetres, Z up). Individual GLBs use
glTF axes and metres. Keep glb/textures alongside the geometry for shared images.
"""

from collections import Counter, deque
import hashlib
import json
import math
import os
from pathlib import Path
import re
import runpy
import struct
import zlib

import unreal as u


def get(obj, key, default=None):
    try:
        return obj.get_editor_property(key)
    except Exception:
        return default


def xyz(v):
    return [v.x, v.y, v.z]


def rgba(v):
    return [v.r, v.g, v.b, v.a]


def asset(obj):
    if obj:
        path = obj.get_path_name()
        package, _, name = path.rpartition(".")
        return package if package.rsplit("/", 1)[-1] == name else path


def digest(key):
    return hashlib.sha256(key.encode()).hexdigest()[:16]


def filename(obj, key):
    stem = re.sub("[^A-Za-z0-9_-]", "_", obj.get_name())[:48]
    return stem + "-" + digest(key)


def is_sky(material):
    while isinstance(material, u.MaterialInstance):
        material = get(material, "parent")
    return get(material, "is_sky", False)


def settings(obj, fields):
    values = {}
    for key in fields.split():
        v = get(obj, key)
        if isinstance(v, (int, float, str)):
            values[key] = v
        elif isinstance(v, (u.Color, u.LinearColor)):
            values[key] = rgba(v)
        elif v is not None:
            values[key] = str(v)
    return values


def normal_png(tga, path):
    """Unreal source TGA is BGR(A), DirectX tangent Y. Convert to glTF RGB PNG."""
    data = tga.read_bytes()
    w, h, bits, flags = struct.unpack_from("<HHBB", data, 12)
    start, n = 18 + data[0], bits // 8
    if data[1:3] != b"\x00\x02" or n not in (3, 4) or flags & 16 or len(data) < start + w * h * n:
        raise ValueError("Expected uncompressed RGB(A) normal texture")
    reverse = bytes(reversed(range(256)))
    rows = bytearray()
    for y in range(h):
        i = start + (y if flags & 32 else h - 1 - y) * w * n
        pixels = data[i : i + w * n]
        row = bytearray(3 * w)
        row[0::3], row[1::3], row[2::3] = (
            pixels[2::n],
            pixels[1::n].translate(reverse),
            pixels[0::n],
        )
        rows.append(0)
        rows.extend(row)

    def chunk(tag, payload):
        return (
            struct.pack(">I", len(payload))
            + tag
            + payload
            + struct.pack(">I", zlib.crc32(tag + payload))
        )

    head = struct.pack(">2I5B", w, h, 8, 2, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", head)
        + chunk(b"IDAT", zlib.compress(rows, 3))
        + chunk(b"IEND", b"")
    )


class Materials:
    """Extract direct samples and simple constant products without a renderer."""

    def __init__(self, folder, warnings):
        self.folder = folder
        self.warnings = warnings
        self.cache = {}
        self.images = {}
        self.sources = {}
        self.decals = {}

    def image(self, texture, normal):
        if not isinstance(texture, u.Texture2D):
            raise ValueError("expected Texture2D")
        # A source imported with FlipGreenChannel already has glTF orientation.
        flip = normal and not get(texture, "flip_green_channel", False)
        key = asset(texture) + ("#normal" if flip else "")
        if key not in self.images:
            path = self.folder / "textures" / (filename(texture, key) + ".png")
            temporary = path.with_suffix(".tga") if flip else path
            task = u.AssetExportTask()
            task.object = texture
            task.automated = True
            task.prompt = False
            task.replace_identical = True
            task.filename = str(temporary)
            task.exporter = u.TextureExporterTGA() if flip else u.TextureExporterPNG()
            try:
                if not u.Exporter.run_asset_export_task(task) or not temporary.is_file():
                    raise ValueError(f"could not export {key}")
                if flip:
                    normal_png(temporary, path)
            finally:
                if flip:
                    temporary.unlink(missing_ok=True)
            self.images[key] = path.relative_to(self.folder).as_posix()
            self.sources[self.images[key]] = dict(
                asset=asset(texture),
                srgb=bool(get(texture, "srgb", True)),
                flipGreenChannel=bool(get(texture, "flip_green_channel", False)),
                invertedGreenOnExport=flip,
            )
        return self.images[key]

    def inline_base(self, root):
        """Read a literal input with no expression node, using UE's own versioned loader."""
        editor_data = get(root, "editor_only_data")
        if not editor_data:
            return None
        path = self.folder / (filename(root, asset(root)) + ".t3d")
        task = u.AssetExportTask()
        task.object = editor_data
        task.automated = True
        task.prompt = False
        task.replace_identical = True
        task.filename = str(path)
        task.exporter = u.ObjectExporterT3D()
        try:
            if not u.Exporter.run_asset_export_task(task) or not path.is_file():
                raise ValueError("could not inspect inline material inputs")
            raw = path.read_bytes()
        finally:
            path.unlink(missing_ok=True)
        text = raw.decode("utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig")
        match = re.search(
            r"^\s*BaseColor=\(UseConstant=True,Constant=\(R=([^,]+),G=([^,]+),B=([^,)]+)",
            text, re.M,
        )
        if not match:
            return None
        rgb = [float(v) for v in match.groups()]
        if not all(math.isfinite(x) for x in rgb):
            raise ValueError("invalid inline base colour")
        # UE 5.9 presents linear FLinearColor here, including migrated older projects.
        return rgb

    @staticmethod
    def resolve(obj):
        overrides = {}
        root = obj
        interchange = False
        while isinstance(root, u.MaterialInstance):
            interchange |= asset(root).startswith("/InterchangeAssets/gltf/MaterialInstances/MI_Default_")
            for kind in ("scalar", "vector", "texture"):
                for param in get(root, kind + "_parameter_values", []):
                    overrides.setdefault(
                        (kind, str(param.parameter_info.name)), param.parameter_value
                    )
            root = get(root, "parent")
        return root, overrides, interchange

    def decal(self, obj):
        """Keep projector inputs separate from glTF mesh materials and their UVs."""
        key = asset(obj)
        if key in self.decals:
            return key
        root, overrides, _ = self.resolve(obj)
        if not isinstance(root, u.Material):
            raise ValueError(f"{key} has no decal graph")
        params = dict(name=obj.get_name(), parent=asset(root))
        for prop in ("BASE_COLOR", "EMISSIVE_COLOR", "OPACITY", "ROUGHNESS", "NORMAL", "METALLIC"):
            try:
                sample = self.channel(root, overrides, prop)
                if not sample:
                    continue
                image, channel, factor = sample
                if prop in ("NORMAL", "METALLIC"):
                    if image or any(factor):
                        raise ValueError("unsupported projector channel")
                    continue
                if image and (image.get("texCoord") or image.get("extensions")):
                    raise ValueError("transformed projector UV")
                params[prop] = dict(image=image, channel=channel or "RGB", factor=factor)
            except Exception as exc:
                self.warnings.add(f"{key} omitted decal {prop}: {exc}")
        self.decals[key] = params
        return key

    @staticmethod
    def glass_ior(root):
        """Read a scalar IOR or an authored air/glass Fresnel interpolation."""
        api = u.MaterialEditingLibrary
        pin = api.get_material_property_input_node(root, u.MaterialProperty.MP_REFRACTION)
        if isinstance(pin, u.MaterialExpressionConstant):
            return float(get(pin, "r"))
        if isinstance(pin, u.MaterialExpressionLinearInterpolate):
            a, b, weight = api.get_inputs_for_material_expression(root, pin)
            if (isinstance(weight, u.MaterialExpressionFresnel)
                    and isinstance(a, u.MaterialExpressionConstant)
                    and isinstance(b, u.MaterialExpressionConstant)
                    and get(a, "r") > 0):
                return float(get(b, "r") / get(a, "r"))
        if pin:
            raise ValueError(pin.get_class().get_name())

    @staticmethod
    def unit_sine(root, node, overrides):
        """The runtime supports positive-half-wave emissive flicker at one Hz."""
        api = u.MaterialEditingLibrary
        if get(node, "period", 1.0) != 1.0:
            return False
        expr, = api.get_inputs_for_material_expression(root, node)
        if isinstance(expr, u.MaterialExpressionTime):
            return True
        if not isinstance(expr, u.MaterialExpressionMultiply):
            return False
        inputs = api.get_inputs_for_material_expression(root, expr)
        if len(inputs) != 2 or not any(isinstance(v, u.MaterialExpressionTime) for v in inputs):
            return False
        param = next((v for v in inputs if isinstance(v, u.MaterialExpressionScalarParameter)), None)
        return bool(param) and overrides.get(
            ("scalar", str(get(param, "parameter_name"))), get(param, "default_value")
        ) == 1.0

    def channel(self, root, overrides, prop, normal=False, extras=None):
        api = u.MaterialEditingLibrary
        pin = getattr(u.MaterialProperty, "MP_" + prop)
        expr = api.get_material_property_input_node(root, pin)
        if not expr:
            return None
        channel = str(api.get_material_property_input_node_output_name(root, pin))
        samples = []
        factor = [1.0, 1.0, 1.0]
        # Visit direct inputs first. Detail masks often sit deeper in a graph.
        pending = deque([(expr, channel)])
        count = 0
        while pending:
            count += 1
            if count > 256:
                raise ValueError("material graph exceeds direct-sample budget")
            node, output = pending.popleft()
            param = str(get(node, "parameter_name", ""))
            if isinstance(node, u.MaterialExpressionTextureSample):
                texture = overrides.get(("texture", param), get(node, "texture"))
                samples.append((texture, node, output))
                continue
            if isinstance(node, u.MaterialExpressionMultiply):
                inputs = api.get_inputs_for_material_expression(root, node)
                outputs = getattr(api, "get_input_node_output_names_for_material_expression", None)
                pins = outputs(node) if outputs else ["", ""]
                for i, (name, child) in enumerate(zip(("const_a", "const_b"), inputs)):
                    if child:
                        pending.append((child, str(pins[i])))
                    else:
                        factor = [x * get(node, name, 1.0) for x in factor]
                continue
            if (extras is not None and prop == "EMISSIVE_COLOR"
                    and isinstance(node, u.MaterialExpressionSine)
                    and not extras.get("schwartzSineHz") and self.unit_sine(root, node, overrides)):
                extras["schwartzSineHz"] = 1.0
                continue
            if isinstance(node, u.MaterialExpressionConstant):
                value = [get(node, "r")] * 3
            elif isinstance(node, u.MaterialExpressionScalarParameter):
                value = [overrides.get(("scalar", param), get(node, "default_value"))] * 3
            elif isinstance(node, u.MaterialExpressionVectorParameter):
                value = rgba(overrides.get(("vector", param), get(node, "default_value")))[:3]
            elif isinstance(
                node, (u.MaterialExpressionConstant3Vector, u.MaterialExpressionConstant4Vector)
            ):
                value = rgba(get(node, "constant"))[:3]
            else:
                function = get(node, "material_function")
                suffix = " " + str(asset(function)) if function else ""
                raise ValueError(node.get_class().get_name() + suffix)
            factor = [a * b for a, b in zip(factor, value)]
        def reference(sample):
            texture, node, _ = sample
            image = dict(uri=self.image(texture, normal))
            uv = get(node, "const_coordinate", 0)
            inputs = api.get_inputs_for_material_expression(root, node)
            coords = inputs[0] if inputs else None
            if isinstance(coords, u.MaterialExpressionTextureCoordinate):
                uv = get(coords, "coordinate_index", 0)
                scale = [get(coords, "u_tiling", 1.0), get(coords, "v_tiling", 1.0)]
                if scale != [1.0, 1.0]:
                    image["extensions"] = {"KHR_texture_transform": {"scale": scale}}
            elif coords:
                self.warnings.add(f"{asset(root)} omitted a computed UV transform.")
            if uv:
                image["texCoord"] = uv
            return image

        image = None
        if samples:
            if len(samples) > 1:
                samples.sort(key=lambda pair: not get(pair[0], "srgb", False))
            image, channel = reference(samples[0]), samples[0][2]
            if len(samples) == 2 and prop == "BASE_COLOR" and extras is not None:
                # The shared UV multiplier lives in the linear mask lane at runtime.
                # Preserve the selected source pin even for sRGB paint masks.
                extras["schwartzBaseProduct"] = dict(
                    multiplierTexture=reference(samples[1]), channel=samples[1][2] or "RGB",
                    srgb=bool(get(samples[1][0], "srgb", True)),
                )
            elif len(samples) > 1:
                self.warnings.add(f"{asset(root)} simplified {prop} to one texture sample.")
        return image, channel, factor

    def interchange(self, key, overrides, mat):
        """Read glTF inputs from Interchange's MI_Default_* material instances.

        The parent material wraps each pin in a material function. Its named
        instance inputs carry the actual maps and multipliers in glTF space.
        """
        pbr = mat["pbrMetallicRoughness"]
        for name, target, slot in (
            ("BaseColor", pbr, "baseColorTexture"),
            ("MetallicRoughness", pbr, "metallicRoughnessTexture"),
            ("Normal", mat, "normalTexture"),
            ("Occlusion", mat, "occlusionTexture"),
            ("Emissive", mat, "emissiveTexture"),
        ):
            texture = overrides.get(("texture", name + "Texture"))
            if texture is None:
                continue
            try:
                ref = dict(uri=self.image(texture, name == "Normal"))
                coord = overrides.get(("scalar", name + "TexCoord"), 0)
                if coord:
                    ref["texCoord"] = int(coord)
                target[slot] = ref
            except Exception as exc:
                self.warnings.add(f"{key} omitted {name} texture: {exc}")
        def colour(name, default):
            v = overrides.get(("vector", name + "Factor"))
            return rgba(v) if v is not None else default
        def multiplier(name, default=1.0):
            return float(overrides.get(("scalar", name), default))
        pbr["baseColorFactor"] = colour("BaseColor", [1.0] * 4)
        pbr["metallicFactor"] = multiplier("MetallicFactor")
        pbr["roughnessFactor"] = multiplier("RoughnessFactor")
        if "normalTexture" in mat:
            mat["normalTexture"]["scale"] = multiplier("NormalScale")
        if "occlusionTexture" in mat:
            mat["occlusionTexture"]["strength"] = multiplier("OcclusionStrength")
        glow = colour("Emissive", [float("emissiveTexture" in mat)] * 3)[:3]
        if max(glow) > 0.0:
            gain = max(1.0, *glow)
            mat["emissiveFactor"] = [v / gain for v in glow]
            if gain > 1:
                mat["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": gain}}

    def convert(self, obj):
        key = asset(obj)
        if key in self.cache:
            return self.cache[key]
        root, overrides, interchange = self.resolve(obj)
        pbr = dict(baseColorFactor=[0.5, 0.5, 0.5, 1.0], metallicFactor=0.0, roughnessFactor=0.5)
        mat = dict(name=obj.get_name() if obj else "Default", pbrMetallicRoughness=pbr)
        self.cache[key] = mat
        if not isinstance(root, u.Material):
            self.warnings.add(f"Used neutral fallback for {key}.")
            return mat
        mat["doubleSided"] = get(root, "two_sided", False)
        blend = str(get(root, "blend_mode"))
        if "MASKED" in blend:
            mat.update(alphaMode="MASK", alphaCutoff=get(root, "opacity_mask_clip_value", 0.333))
            self.warnings.add(f"{key} uses base image alpha as its cutout.")
        elif "TRANSLUCENT" in blend:
            try:
                opacity = self.channel(root, overrides, "OPACITY")
                if not opacity or opacity[0]:
                    raise ValueError("expected constant opacity")
                mat["alphaMode"] = "BLEND"
                pbr["baseColorFactor"][3] = min(1.0, max(0.0, opacity[2][0]))
            except Exception as exc:
                self.warnings.add(f"{key} uses {blend}. Exported as opaque: {exc}")
            if mat.get("alphaMode") == "BLEND":
                try:
                    ior = self.glass_ior(root)
                    if ior is not None and 1 < ior <= 2.5:
                        mat.setdefault("extras", {})["schwartzGlassIOR"] = ior
                except Exception as exc:
                    self.warnings.add(f"{key} omitted REFRACTION: {exc}")
        elif "OPAQUE" not in blend:
            self.warnings.add(f"{key} uses {blend}. Exported as opaque.")
        if interchange:
            self.interchange(key, overrides, mat)
            return mat
        for prop in (
            "BASE_COLOR",
            "EMISSIVE_COLOR",
            "NORMAL",
            "AMBIENT_OCCLUSION",
            "ROUGHNESS",
            "METALLIC",
        ):
            try:
                extras = {}
                sample = self.channel(root, overrides, prop, prop == "NORMAL", extras)
                if not sample and prop == "BASE_COLOR":
                    literal = self.inline_base(root)
                    if literal is not None:
                        sample = (None, "RGB", literal)
                        extras["schwartzInlineBase"] = True
                    else:
                        self.warnings.add(f"{key} has no readable BASE_COLOR. Used neutral grey.")
                if not sample:
                    continue
                if extras:
                    mat.setdefault("extras", {}).update(extras)
                image, channel, factor = sample
                if prop == "BASE_COLOR":
                    pbr["baseColorFactor"][:3] = [min(1.0, max(0.0, f)) for f in factor]
                    if image:
                        pbr["baseColorTexture"] = image
                elif prop == "EMISSIVE_COLOR":
                    gain = max(1.0, *factor)
                    mat["emissiveFactor"] = [max(0.0, v / gain) for v in factor]
                    if gain > 1:
                        mat["extensions"] = {
                            "KHR_materials_emissive_strength": {"emissiveStrength": gain}
                        }
                    if image:
                        mat["emissiveTexture"] = image
                elif prop == "NORMAL" and image:
                    mat["normalTexture"] = image
                elif prop == "AMBIENT_OCCLUSION" and image:
                    if channel not in ("R", "RGB", ""):
                        raise ValueError("expected AO in red")
                    mat["occlusionTexture"] = image
                elif prop in ("ROUGHNESS", "METALLIC"):
                    if image:
                        expected = "G" if prop == "ROUGHNESS" else "B"
                        if (
                            channel != expected
                            or pbr.get("metallicRoughnessTexture", image) != image
                        ):
                            raise ValueError("expected packed roughness G and metallic B")
                        pbr["metallicRoughnessTexture"] = image
                    pbr[prop.lower() + "Factor"] = min(1.0, max(0.0, factor[0]))
            except Exception as exc:
                self.warnings.add(f"{key} omitted {prop}: {exc}")
        return mat


SECTIONS = runpy.run_path(str(Path(__file__).with_name("unreal_sections.py")))


def patch_glb(path, materials, warnings, mesh=None):
    """Keep UE geometry and append image references. NullRHI suppresses glTF textures."""
    raw = path.read_bytes()
    magic, version, length, size, kind = struct.unpack_from("<4sIII4s", raw)
    if (magic, version, length, kind) != (b"glTF", 2, len(raw), b"JSON"):
        raise ValueError("invalid GLB header")
    doc = json.loads(raw[20 : 20 + size])
    primitives = [p for mesh in doc["meshes"] for p in mesh["primitives"]]
    if not primitives:
        raise ValueError("empty GLB")
    binary = raw[20 + size :]
    if mesh is not None and mesh.get_num_sections(0) > len(primitives):
        # NullRHI commandlets can omit the visual editor subsystem instance.
        # Its read-only LOD query uses only mesh data.
        subsystem = (u.get_editor_subsystem(u.StaticMeshEditorSubsystem)
                     or u.get_default_object(u.StaticMeshEditorSubsystem))
        slots = [subsystem.get_lod_material_slot(mesh, 0, i)
                 for i in range(mesh.get_num_sections(0))]
        def section(i):
            return u.ProceduralMeshLibrary.get_section_from_static_mesh(mesh, 0, i)[:2]
        if len(binary) < 8 or binary[4:8] != b"BIN\0":
            raise ValueError("Expected a GLB binary chunk for section recovery")
        body = bytearray(binary[8:])
        repaired = SECTIONS["restore_sections"](doc, primitives, body, slots, section)
        binary = binary[:8] + body
        if repaired:
            warnings.add(f"{mesh.get_name()} rebuilt {repaired} index streams from LOD 0 sections.")
    binary = SECTIONS["normalise_padding"](doc, binary)
    images = {}
    extensions = set(doc.get("extensionsUsed", []))

    def resolve(value):
        if not isinstance(value, dict):
            return value
        result = {}
        for k, v in value.items():
            if k.endswith("Texture") and "uri" in v:
                ref = v.copy()
                ref["index"] = images.setdefault(ref.pop("uri"), len(images))
                extensions.update(ref.get("extensions", {}))
                result[k] = ref
            else:
                result[k] = resolve(v)
        return result

    if len(materials) == 1 or len(materials) == len(primitives):
        doc["materials"] = [resolve(m) for m in materials]
        for i, prim in enumerate(primitives):
            prim["material"] = 0 if len(materials) == 1 else i
        if images:
            doc["images"] = [{"uri": name} for name in images]
            doc["textures"] = [{"source": i} for i in images.values()]
        if any("extensions" in m for m in materials):
            extensions.add("KHR_materials_emissive_strength")
        if extensions:
            doc["extensionsUsed"] = sorted(extensions)
    else:
        warnings.add(
            f"{path.name} material slot count differs from section count. Kept glTF defaults."
        )
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    header += b" " * (-len(header) % 4)
    path.write_bytes(
        struct.pack("<4sIII4s", magic, version, length + len(header) - size, len(header), kind)
        + header
        + binary
    )
    return sum(doc["accessors"][p["indices"]]["count"] // 3 for p in primitives)


CAMERA = """current_focal_length current_aperture current_focus_distance field_of_view
          aspect_ratio constrain_aspect_ratio current_horizontal_fov current_vertical_fov
          projection_mode ortho_width"""
LIGHT = """intensity intensity_units light_color attenuation_radius source_radius
         source_width source_height source_length inner_cone_angle outer_cone_angle
         temperature use_temperature indirect_lighting_intensity cast_shadows
         volumetric_scattering_intensity"""
KINDS = (
    (u.StaticMeshComponent, "StaticMeshActor"),
    (u.DecalComponent, "DecalActor"),
    (u.CineCameraComponent, "CineCameraActor"),
    (u.CameraComponent, "CameraActor"),
    (u.DirectionalLightComponent, "DirectionalLight"),
    (u.SpotLightComponent, "SpotLight"),
    (u.RectLightComponent, "RectLight"),
    (u.PointLightComponent, "PointLight"),
    (u.SkyLightComponent, "SkyLight"),
)


class Scene:
    def __init__(self, folder):
        self.folder = folder
        (folder / "glb/textures").mkdir(parents=True)
        self.warnings = set()
        self.unsupported = Counter()
        self.skipped = Counter()
        self.rows = []
        self.pending = {}
        self.meshes = {}
        self.materials = Materials(folder / "glb", self.warnings)
        self.names = Counter()
        self.physics_components = {}

    def add(self, actor, cls, transform, component=None, instance=None, **extra):
        p, q, s = transform.translation, transform.rotation, transform.scale3d
        if not all(math.isfinite(x) for x in (*xyz(p), *xyz(q), q.w, *xyz(s))):
            self.skipped["nonfinite transform"] += 1
            return
        if "mesh" in extra and min(map(abs, xyz(s))) < 1.0e-8:
            self.skipped["zero scale"] += 1
            return
        name = actor.get_name()
        self.names[name] += 1
        row = dict(
            name=name if self.names[name] == 1 else f"{name}.{self.names[name]}",
            label=actor.get_actor_label(),
            cls=cls,
            actor=name,
            actor_cls=actor.get_class().get_name(),
            component=component.get_name() if component else None,
            visible=True,
            settings={},
            p=xyz(p),
            q=[*xyz(q), q.w],
            s=xyz(s),
            forward=xyz(transform.transform_direction(u.Vector(1, 0, 0))),
            up=xyz(transform.transform_direction(u.Vector(0, 0, 1))),
        )
        row.update(extra)
        if instance is not None:
            row["instance"] = instance
        self.rows.append(row)
        if cls == "StaticMeshActor" and component is not None:
            self.physics_components[row["name"]] = component

    def component(self, actor, comp, cls):
        if cls.endswith("CameraActor"):
            props = settings(comp, CAMERA)
            props.update(settings(get(comp, "filmback"), "sensor_width sensor_height"))
            self.add(actor, cls, comp.get_world_transform(), comp, settings=props)
            return
        if (
            not get(comp, "visible", True)
            or get(comp, "hidden_in_game", False)
            or get(comp, "visible_in_scene_capture_only", False)
        ):
            self.skipped["hidden component"] += 1
            return
        if cls == "DecalActor":
            key = self.materials.decal(comp.get_decal_material())
            self.add(actor, cls, comp.get_world_transform(), comp, material=key,
                     size=xyz(comp.decal_size), order=get(comp, "sort_order", 0))
            return
        if cls != "StaticMeshActor":
            self.add(actor, cls, comp.get_world_transform(), comp, settings=settings(comp, LIGHT))
            return
        mesh = get(comp, "static_mesh")
        if not mesh:
            self.skipped["missing static mesh"] += 1
            return
        if isinstance(comp, u.SplineMeshComponent):
            self.warnings.add("Spline mesh components use undeformed geometry.")
        key = asset(mesh)
        mats = list(comp.get_materials())
        if mats and all(is_sky(m) for m in mats):
            self.skipped["sky material replaced by Schwartz sky"] += 1
            return
        ids = [asset(m) for m in mats]
        if ids != [asset(slot.material_interface) for slot in mesh.static_materials]:
            key += "#" + digest(json.dumps(ids))
        extra = dict(mesh=key, materials=ids, cast_shadow=get(comp, "cast_shadow", True))
        before = len(self.rows)
        if isinstance(comp, u.InstancedStaticMeshComponent):
            count = comp.get_instance_count()
            if not count:
                self.skipped["empty instance group"] += 1
            for i in range(count):
                t = comp.get_instance_transform(i, world_space=True)
                if t is None:
                    self.skipped["missing instance transform"] += 1
                else:
                    self.add(actor, cls, t, comp, i, **extra)
        else:
            self.add(actor, cls, comp.get_world_transform(), comp, **extra)
        if len(self.rows) > before:
            self.pending.setdefault(key, (mesh, mats))

    def visit(self, actor):
        if get(actor, "is_editor_only_actor", False):
            self.skipped["editor only actor"] += 1
            return
        if isinstance(actor, u.PlayerStart):
            self.add(actor, "PlayerStart", actor.get_actor_transform())
            return
        if get(actor, "hidden", False) and not isinstance(actor, u.CameraActor):
            self.skipped["hidden actor"] += 1
            return
        if os.getenv("SCHWARTZ_LANDSCAPES") == "1" and isinstance(actor, u.Landscape):
            try:
                terrain = runpy.run_path(str(Path(__file__).with_name("unreal_landscape.py")))
                terrain["export_landscape"](self, actor)
                return
            except Exception as exc:
                self.warnings.add(f"Skipped Landscape {actor.get_actor_label()}: {exc}")
        found = False
        for comp in actor.get_components_by_class(u.SceneComponent):
            cls = next((name for t, name in KINDS if isinstance(comp, t)), None)
            if not cls or get(comp, "is_editor_only", False):
                continue
            found = True
            try:
                self.component(actor, comp, cls)
            except Exception as exc:
                self.skipped["component error"] += 1
                self.warnings.add(f"{comp.get_path_name()}: {exc}")
        if not found:
            self.unsupported[actor.get_class().get_name()] += 1

    def export(self):
        opt = u.GLTFExportOptions()
        opt.bake_material_inputs = u.GLTFMaterialBakeMode.DISABLED
        opt.texture_image_format = u.GLTFTextureImageFormat.NONE
        opt.export_vertex_colors = False
        opt.use_mesh_quantization = False
        opt.export_uniform_scale = 0.01
        opt.default_level_of_detail = 0
        for key, (mesh, mats) in sorted(self.pending.items()):
            path = self.folder / "glb" / (filename(mesh, key) + ".glb")
            try:
                u.GLTFExporter.export_to_gltf(mesh, str(path), opt, set())
                count = patch_glb(path, [self.materials.convert(m) for m in mats], self.warnings, mesh)
                bounds = mesh.get_bounds()
                self.meshes[key] = dict(
                    file=path.relative_to(self.folder).as_posix(),
                    name=mesh.get_name(),
                    source=asset(mesh),
                    triangles=count,
                    materials=[asset(m) for m in mats],
                    slots=[str(s.material_slot_name) for s in mesh.static_materials],
                    bounds=[xyz(bounds.origin), xyz(bounds.box_extent)],
                )
            except Exception as exc:
                self.warnings.add(f"Failed to export {key}: {exc}")
                path.unlink(missing_ok=True)
        kept = [row for row in self.rows if "mesh" not in row or row["mesh"] in self.meshes]
        if len(kept) != len(self.rows):
            self.skipped["mesh export failure"] += len(self.rows) - len(kept)
        self.rows = kept


def run():
    level = os.environ["SCHWARTZ_MAP"]
    folder = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if (folder / "scene.json").exists() or (folder / "glb").exists():
        raise RuntimeError("Use a fresh export directory")
    if not u.get_editor_subsystem(u.LevelEditorSubsystem).load_level(level):
        raise RuntimeError("Failed to load " + level)
    scene = Scene(folder)
    partition = runpy.run_path(str(Path(__file__).with_name("unreal_partition.py")))
    actors, coverage = partition["actors_and_coverage"](u)
    adapter = runpy.run_path(str(Path(__file__).with_name("unreal_vehicle.py")))
    vehicles = adapter["collect"](u, actors, scene, patch_glb)
    startup = runpy.run_path(str(Path(__file__).with_name("unreal_startup.py")))
    launch = startup["collect"](u, actors, scene, vehicles, adapter["collect"], patch_glb)
    for actor in sorted(actors, key=lambda a: a.get_path_name()):
        if actor.get_name() not in vehicles:
            scene.visit(actor)
    scene.export()
    source = dict(
        project=Path(u.Paths.get_project_file_path()).name,
        map=level,
        engine=u.SystemLibrary.get_engine_version(),
        units="cm",
        up="Z",
        loaded_actors=len(actors),
        partition=coverage,
    )
    result = dict(
        version=1,
        source=source,
        actors=scene.rows,
        meshes=scene.meshes,
        materials={k: v for k, v in scene.materials.cache.items() if k},
        decalMaterials=scene.materials.decals,
        textureSources=scene.materials.sources,
        unsupported=scene.unsupported,
        skipped=scene.skipped,
        warnings=sorted(scene.warnings),
    )
    physics = runpy.run_path(str(Path(__file__).with_name("unreal_chaos_export.py")))
    if launch:
        result["startup"] = launch
    if vehicles:
        result["vehicles"] = list(vehicles.values())
    physics["collect"](u, actors, scene.physics_components, result, scene, patch_glb)
    if os.getenv("SCHWARTZ_OCEAN_RESEARCH") == "1":
        adapter = runpy.run_path(str(Path(__file__).with_name("unreal_ocean.py")))
        result["ocean"] = adapter["collect"](actors)
    shot = runpy.run_path(str(Path(__file__).with_name("unreal_shot_export.py")))
    result["shot"] = shot["collect"](actors, source, u)
    (folder / "scene.json").write_text(
        json.dumps(result, indent=2, allow_nan=False), encoding="utf-8"
    )
    print(
        f"Schwartz exported {len(scene.rows)} placements and {len(scene.meshes)} GLBs to {folder}"
    )
    if not result["meshes"] and not vehicles and not result.get("cloth"):
        raise RuntimeError(
            "No visible static mesh exported. See skipped counts and warnings in scene.json."
        )


run()
