"""CPU checks for material ingestion, instance precedence and baked texture bytes."""

from io import BytesIO
import json
from pathlib import Path
import runpy
import struct
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]


def colour(r, g, b, a=1):
    return SimpleNamespace(r=r, g=g, b=b, a=a)


def override(name, value):
    return SimpleNamespace(parameter_info=SimpleNamespace(name=name), parameter_value=value)


def tga(rows, bits=32, top=True):
    height, width = len(rows), len(rows[0])
    header = struct.pack("<BBB9xHHBB", 0, 0, 3 if bits == 8 else 2, width, height, bits, 32 if top else 0)
    data = bytearray()
    for row in rows if top else reversed(rows):
        for pixel in row:
            bgr = (pixel[2], pixel[1], pixel[0], pixel[3])
            data.extend(bgr[:bits//8])
    return header + data


class Object:
    def __init__(self, path=None, **properties):
        self.path = path or f"Default__{id(self)}"
        self.fields, self.props = properties, {}

    def get_path_name(self):
        return self.path

    def get_name(self):
        return self.path.rsplit("/", 1)[-1]

    def get_class(self):
        return SimpleNamespace(get_name=lambda: type(self).__name__)

    def get_editor_property(self, key):
        return self.fields[key]


class API:
    @staticmethod
    def get_material_property_input_node(root, prop):
        return root.props.get(prop, (None, ""))[0]

    @staticmethod
    def get_material_property_input_node_output_name(root, prop):
        return root.props[prop][1]

    @staticmethod
    def get_inputs_for_material_expression(root, expr):
        return expr.children

    @staticmethod
    def get_input_node_output_names_for_material_expression(expr):
        return expr.links


class Exporter:
    @staticmethod
    def run_asset_export_task(task):
        data = task.object.fields["pixels"]
        if isinstance(task.exporter, ue.TextureExporterTGA):
            Path(task.filename).write_bytes(data)
        else:
            Image.open(BytesIO(data), formats=["TGA"]).save(task.filename)
        return True


ue = SimpleNamespace(MaterialEditingLibrary=API, AssetExportTask=Object, Exporter=Exporter)
for name in ("MaterialInstance", "Material", "Texture2D", "TextureExporterTGA", "TextureExporterPNG",
             "StaticMeshComponent", "DecalComponent", "CineCameraComponent", "CameraComponent",
             "DirectionalLightComponent", "SpotLightComponent", "RectLightComponent", "PointLightComponent",
             "SkyLightComponent"):
    setattr(ue, name, type(name, (Object,), {}))
ue.MaterialProperty = SimpleNamespace(**{"MP_"+name: name for name in (
    "BASE_COLOR", "EMISSIVE_COLOR", "NORMAL", "ROUGHNESS", "METALLIC", "AMBIENT_OCCLUSION",
    "OPACITY_MASK", "OPACITY", "REFRACTION")})


def node(kind, *inputs, **kw):
    name = "MaterialExpression"+kind
    cls = getattr(ue, name, None)
    if not cls:
        base = ue.MaterialExpressionTextureSample if kind == "TextureSampleParameter2D" else Object
        cls = type(name, (base,), {})
        setattr(ue, name, cls)
    obj = cls(**kw)
    obj.children, obj.links = [], []
    for item in inputs:
        child, output = item if isinstance(item, tuple) else (item, "")
        obj.children.append(child)
        obj.links.append(output)
    return obj


for name in ("Constant", "Constant3Vector", "Constant4Vector", "ScalarParameter", "VectorParameter",
             "Time", "Sine", "Multiply", "LinearInterpolate", "Fresnel", "TextureSample",
             "TextureCoordinate"):
    node(name)


def scalar(n):
    return node("Constant", r=n)


def vec(*v):
    if len(v) == 2:
        return node("Constant2Vector", r=v[0], g=v[1])
    return node("Constant3Vector", constant=colour(*v))


def texture(name="Grid", rows=None, srgb=False, flip=False):
    if rows is None:
        rows = [[(0, 64, 128, 255), (255, 190, 220, 100)]]
    return ue.Texture2D("/Game/"+name, pixels=tga(rows), srgb=srgb, flip_green_channel=flip)


def sample(tex, uv=None, normal=False):
    return node("TextureSample", uv, texture=tex, sampler_type="NORMAL" if normal else "COLOR")


def material(blend="OPAQUE", **props):
    obj = ue.Material("/Game/Parent", blend_mode=blend)
    obj.props = {k:v if isinstance(v, tuple) else (v, "") for k, v in props.items()}
    return obj


with patch.dict("sys.modules", unreal=ue):
    exporter = runpy.run_path(str(ROOT / "tools/agent/unreal_export.py"))
m = exporter["MATERIALS"]


class Translation(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "textures").mkdir()
        self.handler = exporter["Materials"](self.root, set())

    def convert(self, obj):
        self.mat = self.handler.convert(obj)
        self.pbr = self.mat["pbrMetallicRoughness"]
        self.record = self.handler.records[obj.path]
        self.notes = self.record["properties"]
        json.dumps(self.record, allow_nan=False)
        return self.mat

    def pixels(self, ref):
        with Image.open(self.root / ref["uri"]) as image:
            return list(struct.iter_unpack("4B", image.convert("RGBA").tobytes()))

    def test_inheritance_and_reimport(self):
        tex = node("TextureSampleParameter2D", parameter_name="Paint", texture=texture("Default"))
        graph = material(BASE_COLOR=node("Multiply", tex, node("VectorParameter", parameter_name="Tint",
                                                               default_value=colour(1,1,1))),
                         ROUGHNESS=node("ScalarParameter", parameter_name="Rough", default_value=0.5))
        parent = ue.MaterialInstance("/Game/Instance", parent=graph,
                  scalar_parameter_values=[override("Rough", 0.6)],
                  vector_parameter_values=[override("Tint", colour(0.9,0.2,0.1))])
        child = ue.MaterialInstance("/Game/Child", parent=parent,
                 scalar_parameter_values=[override("Rough", 0.3)],
                 texture_parameter_values=[override("Paint", texture("ChildPaint"))])
        original = self.convert(child)
        self.assertEqual(self.pbr["roughnessFactor"], 0.3)
        self.assertEqual(self.pbr["baseColorFactor"], [0.9,0.2,0.1,1.0])
        self.assertEqual(self.record["parent"], "/Game/Instance")
        self.assertEqual(self.record["root"], graph.path)
        self.assertEqual(self.record["overrides"], {
            "scalar":{"Rough":0.3}, "vector":{"Tint":[0.9,0.2,0.1,1.0]},
            "texture":{"Paint":"/Game/ChildPaint"}})
        self.assertEqual(self.notes["BASE_COLOR"]["textures"], ["/Game/ChildPaint"])
        again = exporter["Materials"](self.root, set())
        self.assertEqual(again.convert(child), original)
        self.assertEqual(again.records[child.path], self.record)
        self.convert(parent)
        self.assertEqual(self.pbr["roughnessFactor"], 0.6)

    def test_affine_uv_colour_mask_and_repeat(self):
        coords = node("TextureCoordinate", u_tiling=2.0, v_tiling=3.0, coordinate_index=1)
        uv = node("Add", node("Multiply", coords, vec(0.5, 2)), vec(0.125, -0.5))
        src = sample(texture(), uv)
        red = node("ComponentMask", src, r=True)
        lerp = node("LinearInterpolate", vec(1,0,0), vec(0,1,0), red)
        out = node("Add", node("Multiply", lerp, scalar(0.5)), vec(0,0,0.25))
        obj = material("MASKED", BASE_COLOR=out, OPACITY_MASK=(src,"A"))
        self.convert(obj)
        ref = self.pbr["baseColorTexture"]
        self.assertEqual(ref["texCoord"],1)
        self.assertEqual(ref["extensions"]["KHR_texture_transform"], {"scale":[1,6], "offset":[.125,-.5]})
        self.assertEqual(self.pixels(ref), [(188,0,137,255), (0,188,137,100)])
        self.assertEqual(self.notes["BASE_COLOR"]["status"],"baked")
        self.assertEqual(self.notes["OPACITY_MASK"]["images"], [ref["uri"]])
        data = (self.root/ref["uri"]).read_bytes()
        again = exporter["Materials"](self.root, set())
        self.assertEqual(again.convert(obj),self.mat)
        self.assertEqual((self.root/ref["uri"]).read_bytes(),data)
        self.assertFalse(list((self.root / "textures").glob("*.tga")))

    def test_packed_channels_and_constants(self):
        src = sample(texture())
        expr = node("OneMinus", (src,"R"))
        self.convert(material(BASE_COLOR=node("Add",vec(.2,.3,.4),scalar(.2)), ROUGHNESS=expr,
                              METALLIC=(src,"B"), AMBIENT_OCCLUSION=scalar(.75)))
        self.assertEqual(self.pixels(self.pbr["metallicRoughnessTexture"]),
                         [(255,255,128,255),(255,0,220,255)])
        self.assertEqual(self.pixels(self.mat["occlusionTexture"]), [(191,255,255,255)])
        self.assertEqual(self.pbr["metallicFactor"],1.0)
        self.assertEqual(self.pbr["roughnessFactor"],1.0)
        self.assertEqual(self.pbr["baseColorFactor"], [.4,.5,.4+.2,1.0])
        self.assertEqual(self.notes["BASE_COLOR"]["status"], "constant")

    def test_existing_product_and_sine(self):
        grid, mask = sample(texture("Colour",srgb=True)), sample(texture("Mask"))
        time = node("Sine", node("Time"), period=1.0)
        self.convert(material(BASE_COLOR=node("Multiply",grid,(mask,"R")),
                              ROUGHNESS=(mask,"G"), METALLIC=(mask,"B"),
                              EMISSIVE_COLOR=node("Multiply", time, scalar(4))))
        product = self.mat["extras"]["schwartzBaseProduct"]
        self.assertEqual(product["channel"], "R")
        self.assertEqual(product["multiplierTexture"], self.pbr["metallicRoughnessTexture"])
        self.assertEqual(self.mat["extras"]["schwartzSineHz"],1.0)
        self.assertEqual(self.notes["EMISSIVE_COLOR"]["status"],"runtime")
        self.assertEqual(self.mat["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],4)
        self.assertFalse(self.handler.warnings)

    def test_normal_handedness(self):
        tex = texture("Normal", [[(128,191,238,255)]])
        expr = node("Normalize", sample(tex,normal=True))
        self.convert(material(BASE_COLOR=scalar(.1), NORMAL=expr))
        baked = self.pixels(self.mat["normalTexture"])[0]
        self.assertEqual(baked[:2], (128,64))
        self.assertEqual(self.notes["NORMAL"]["status"], "baked")
        self.assertGreater(baked[2],230)

    def test_interchange_and_decal(self):
        mat = material(BASE_COLOR=sample(texture("Decal")), OPACITY=scalar(.6))
        self.assertEqual(self.handler.decal(mat),mat.path)
        self.assertIn("image",self.handler.decals[mat.path]["BASE_COLOR"])
        mi=ue.MaterialInstance("/InterchangeAssets/gltf/MaterialInstances/MI_Default_Simple",parent=mat,
             texture_parameter_values=[override("NormalTexture",texture("N",flip=True))])
        self.convert(mi)
        self.assertEqual(self.notes["NORMAL"]["textures"],["/Game/N"])
        self.assertEqual(self.mat["normalTexture"]["scale"],1.0)
        self.assertFalse(self.handler.warnings)

    def test_dynamic_and_unsupported(self):
        graph=material(BASE_COLOR=sample(texture(), node("Panner", node("Time"))),
                       EMISSIVE_COLOR=node("Sine", node("Time"), period=3),
                       NORMAL=node("MaterialFunctionCall"),
                       ROUGHNESS=node("Multiply",vec(1,2),vec(1,2,3)),
                       METALLIC=node("ScalarParameter", use_custom_primitive_data=True))
        self.convert(graph)
        for prop in ("BASE_COLOR","EMISSIVE_COLOR","METALLIC"):
            self.assertEqual(self.notes[prop]["status"],"dynamic",prop)
        self.assertIn("Panner",self.notes["BASE_COLOR"]["reason"])
        self.assertIn("Incompatible",self.notes["ROUGHNESS"]["reason"])
        self.assertEqual(self.notes["NORMAL"]["status"],"unsupported")
        self.assertEqual(len(self.handler.warnings),5)
        self.assertFalse(list((self.root/"textures").iterdir()))

    def test_bounded_graph(self):
        cycle = node("Multiply", scalar(1), scalar(2))
        cycle.children[0] = cycle
        deep=scalar(0)
        for _ in range(m["MAX_DEPTH"]):
            deep=node("OneMinus",deep)
        self.convert(material(BASE_COLOR=cycle,ROUGHNESS=deep,EMISSIVE_COLOR=scalar(float("inf"))))
        self.assertIn("Cycle", self.notes["BASE_COLOR"]["reason"])
        self.assertIn("budget", self.notes["ROUGHNESS"]["reason"])
        self.assertIn("finite", self.notes["EMISSIVE_COLOR"]["reason"])

    def test_mask_order_and_grey_broadcast(self):
        image = sample(texture("Colour", srgb=True))
        mask = sample(texture("Mask", srgb=True))
        grey = texture("Mono", srgb=True)
        grey.fields["pixels"] = tga([[(10,10,10,255),(150,150,150,255)]], bits=8)
        self.convert(material(BASE_COLOR=node("Multiply", (mask,"B"), image),
                              EMISSIVE_COLOR=node("Multiply", (sample(grey), "R"), scalar(.2))))
        self.assertIn("Colour-", self.pbr["baseColorTexture"]["uri"])
        self.assertEqual(self.mat["extras"]["schwartzBaseProduct"]["channel"],"B")
        self.assertIn("Mono-",self.mat["emissiveTexture"]["uri"])
        self.assertEqual(self.mat["emissiveFactor"], [.2]*3)
        self.assertEqual(self.handler.baked_bytes, 0)
        self.assertFalse(self.handler.warnings)

    def test_linear_bake_and_hdr_emission(self):
        middle = sample(texture("Grey", [[(128,128,128,255)]],srgb=True))
        expr = node("LinearInterpolate", middle, vec(0,0,0), scalar(.5))
        bright = node("Add", sample(texture("Bright", [[(255,0,0,255)]])), vec(1,0,0))
        self.convert(material(BASE_COLOR=expr, EMISSIVE_COLOR=bright))
        self.assertEqual(self.pixels(self.pbr["baseColorTexture"]), [(92,92,92,255)])
        self.assertEqual(self.pixels(self.mat["emissiveTexture"]), [(255,0,0,255)])
        self.assertEqual(self.mat["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],2)
        self.assertFalse(self.handler.warnings)

    def test_shared_product_does_not_expand_exponentially(self):
        pattern = sample(texture())
        for _ in range(32):
            pattern = node("Multiply", pattern, pattern)
        self.convert(material(BASE_COLOR=pattern))
        self.assertEqual(self.notes["BASE_COLOR"]["status"],"baked")
        self.assertEqual(self.pixels(self.pbr["baseColorTexture"])[0], (0,0,0,255))

    def test_bake_limits_and_non_finite(self):
        expr = m["Expr"]("texture", 4, data=("/asset", (0,(1,1),(0,0)), False))
        def load(key, budget):
            self.assertEqual(key, "/asset")
            self.assertGreater(budget,100)
            return m["Source"](tga([[(255,10,128,255)]*4]*2),False,False)
        data, _, _, size = m["bake"]("base", [expr], load, edge=2)
        self.assertEqual(size,(2,2))
        self.assertEqual(Image.open(BytesIO(data)).size,size)
        with self.assertRaisesRegex(ValueError,"Invalid static bake request"):
            m["bake"]("base",[expr],load,edge=8192)
        with self.assertRaisesRegex(ValueError,"zero"):
            m["bake"]("base",[m["combine"]("div",[expr,m["literal"](0)])],load)

    def test_static_outputs_can_patch_a_glb(self):
        source=sample(texture())
        expr=node("LinearInterpolate",vec(.1,0,0),vec(0,.1,0),(source,"R"))
        self.convert(material(BASE_COLOR=expr))
        doc=dict(asset={"version":"2.0"}, meshes=[{"primitives":[{"indices":0}]}],
                 accessors=[{"count":3}])
        head=json.dumps(doc).encode()
        head+=b" "*(-len(head)%4)
        file=self.root/"source.glb"
        file.write_bytes(struct.pack("<4sIII4s",b"glTF",2,20+len(head),len(head),b"JSON")+head)
        self.assertEqual(exporter["patch_glb"](file,[self.mat],set()),1)
        patched=json.loads(file.read_bytes()[20:])
        self.assertEqual(patched["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"],{"index":0})
        self.assertEqual(patched["images"][0],self.pbr["baseColorTexture"])
        self.assertEqual(patched["textures"],[{"source":0}])

    def test_projector_source_decisions(self):
        image = sample(texture("Colour", srgb=True))
        mask = sample(texture("Detail"))
        graph = material(BASE_COLOR=node("Multiply", image, mask), OPACITY=(image, "A"),
                         EMISSIVE_COLOR=node("Time"), NORMAL=mask, METALLIC=scalar(0),
                         ROUGHNESS=scalar(.4))
        obj = ue.MaterialInstance("/Game/Projector", parent=graph)
        self.assertEqual(self.handler.decal(obj), obj.path)
        self.assertNotIn(obj.path, self.handler.records)
        info = self.handler.decal_records[obj.path]
        self.assertEqual(info["parent"], graph.path)
        self.assertEqual(info["root"], graph.path)
        notes = info["properties"]
        self.assertEqual(notes["BASE_COLOR"]["status"], "approximate")
        self.assertEqual(notes["BASE_COLOR"]["textures"], ["/Game/Colour", "/Game/Detail"])
        self.assertEqual(notes["BASE_COLOR"]["images"], notes["OPACITY"]["images"])
        self.assertEqual(notes["OPACITY"]["status"], "direct")
        self.assertEqual(notes["EMISSIVE_COLOR"]["status"], "dynamic")
        self.assertEqual(notes["METALLIC"]["status"], "constant")
        self.assertEqual(notes["ROUGHNESS"]["status"], "constant")
        self.assertEqual(notes["NORMAL"]["status"], "unsupported")
        self.assertNotIn("NORMAL", self.handler.decals[obj.path])
        self.assertFalse(notes["NORMAL"]["images"])
        self.assertEqual(len(self.handler.warnings), 3)
        json.dumps(info, allow_nan=False)

    def test_conflicting_mapping_and_nonrepeat(self):
        base, data = texture("Base"), texture("Masks")
        base.fields["address_x"] = "TA_CLAMP"
        sample_data = sample(data, node("TextureCoordinate", u_tiling=2))
        self.convert(material(BASE_COLOR=sample(base), ROUGHNESS=(sample_data, "G"),
                              METALLIC=(sample_data, "B")))
        self.assertEqual(self.notes["BASE_COLOR"]["status"], "approximate")
        self.assertIn("addressing", self.notes["BASE_COLOR"]["reason"])
        for prop in ("ROUGHNESS", "METALLIC"):
            self.assertEqual(self.notes[prop]["status"], "approximate")
            self.assertIn("UV mapping", self.notes[prop]["reason"])
        self.assertEqual(len(self.handler.warnings), 3)

    def test_unsupported_mask_preserves_base(self):
        base = sample(texture("Paint"))
        mask = sample(texture("Detail"), node("TextureCoordinate", coordinate_index=1))
        self.convert(material("MASKED", BASE_COLOR=base, OPACITY_MASK=(mask, "R")))
        self.assertIn("baseColorTexture", self.pbr)
        self.assertEqual(self.notes["BASE_COLOR"]["status"], "direct")
        self.assertEqual(self.notes["OPACITY_MASK"]["status"], "approximate")
        self.assertIn("different UV sets", self.notes["OPACITY_MASK"]["reason"])

    def test_constant_cutout_replaces_source_alpha(self):
        self.convert(material("MASKED", BASE_COLOR=sample(texture()), OPACITY_MASK=scalar(.5)))
        pixels = self.pixels(self.pbr["baseColorTexture"])
        self.assertEqual([p[3] for p in pixels], [128, 128])
        self.assertEqual(self.pbr["baseColorFactor"][3], 1)
        self.assertEqual(self.notes["OPACITY_MASK"]["status"], "baked")

    def test_packed_error_is_attributed_to_affected_input(self):
        map_ = texture()
        map_.fields["pixels"] = b"bad"
        self.convert(material(BASE_COLOR=scalar(.3), METALLIC=(sample(map_), "G")))
        self.assertNotIn("ROUGHNESS", self.notes)
        self.assertEqual(self.notes["METALLIC"]["status"], "unsupported")
        self.assertEqual(len(self.handler.warnings), 1)
        self.assertFalse(list((self.root / "textures").glob("*.tga")))

    def test_instance_cycle_and_invalid_override(self):
        bad = ue.MaterialInstance("/Game/Cycle")
        bad.fields["parent"] = bad
        self.assertFalse(exporter["is_sky"](bad))
        self.convert(bad)
        self.assertEqual(self.notes["BASE_COLOR"]["status"], "unsupported")
        self.assertIn("instance chain", self.notes["BASE_COLOR"]["reason"])
        obj = ue.MaterialInstance("/Game/Invalid", parent=material(BASE_COLOR=scalar(.4)),
                                  vector_parameter_values=[override("Tint", colour(float("nan"), 1, 1))])
        self.convert(obj)
        self.assertEqual(self.record["invalidOverrides"][0]["name"], "Tint")
        self.assertEqual(self.record["overrides"]["vector"], {})
        self.assertEqual(self.pbr["baseColorFactor"][:3], [.4, .4, .4])

    def test_nonperiodic_uvs(self):
        src = texture()
        a,b = sample(src), sample(src,node("TextureCoordinate",u_tiling=1.5))
        self.convert(material(BASE_COLOR=node("Add",a,b)))
        self.assertIn("repeat period",self.notes["BASE_COLOR"]["reason"])
        self.assertNotIn("baseColorTexture",self.pbr)

    def test_source_bounds_and_colour(self):
        source = m["Source"]
        raw = tga([[(255,0,0,255)],[(0,0,0,0)]],top=False)
        image=source(raw,True,False)
        self.assertEqual(image.sample(.5,.25,False), (1,0,0,1))
        self.assertEqual(image.sample(.5,.5,False), (.5,0,0,.5))
        self.assertEqual(image.sample(-.5,-.5,False), (.5,0,0,.5))
        for bad in (b"",raw[:-1],bytes(18)):
            with self.assertRaises(ValueError):
                source(bad,True,False)


if __name__ == "__main__":
    unittest.main()
