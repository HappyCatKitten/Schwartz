"""Fresh disposable UE commandlet fixture. The input textures are generated.
Creates no saved assets. Use a throwaway empty project's Content folder.
Set SCHWARTZ_MATERIAL_PROBE to a fresh directory outside the project.
"""
from pathlib import Path
import hashlib
import json
import os
import runpy


def require(ok, text):
    if not ok:
        raise RuntimeError(text)


def run():
    import unreal as u

    dest = Path(os.environ["SCHWARTZ_MATERIAL_PROBE"])
    stage = dest / "glb"
    (stage / "textures").mkdir(parents=True)
    obj_path = Path(__file__).resolve().parents[1] / "tools/agent/unreal_export.py"
    exporter = runpy.run_path(str(obj_path))
    helper, api = exporter["MATERIALS"], u.MaterialEditingLibrary
    content = Path(u.Paths.convert_relative_path_to_full(u.Paths.project_content_dir()))
    bucket = "SchwartzMaterialProbe"
    require(not (content / bucket).exists(), "Expected an unused temporary package path")
    require(not dest.resolve().is_relative_to(content.resolve()), "Output must be outside Content")
    inputs = {}

    def image(name, index):
        # The alpha channel is a numeric mask independent of colour conversion.
        raw = bytearray()
        for y in range(16):
            for x in range(16):
                value = ((x*13 + y*31) * (2*index+1) + index*53) & 255
                raw.extend((25+8*x, 20+8*y, 31, value))
        source = dest / (name+".png")
        source.write_bytes(helper["png"](16, 16, raw))
        task = u.AssetImportTask()
        for key, value in dict(filename=str(source), destination_path="/Game/"+bucket,
                               destination_name=name, automated=True, save=False,
                               replace_existing=False, factory=u.TextureFactory()).items():
            task.set_editor_property(key, value)
        u.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
        textures = [obj for obj in task.get_objects() if isinstance(obj, u.Texture2D)]
        require(len(textures) == 1, f"Expected one in-memory texture {name}")
        texture = textures[0]
        inputs[exporter["asset"](texture)] = dict(file=source.name, index=index,
                                                    sha256=hashlib.sha256(source.read_bytes()).hexdigest())
        return texture

    default = image("SWDefault", 0)
    first, second = image("SWFirst", 1), image("SWSecond", 2)
    root = u.Material(name="SWParent")
    require("Transient" in root.get_path_name(), "Parent material must be transient")

    def expression(kind, **props):
        expr = api.create_material_expression(root, getattr(u, "MaterialExpression"+kind))
        require(expr, f"Cannot create {kind}")
        for key, value in props.items():
            expr.set_editor_property(key, value)
        return expr

    def wire(src, dest, slot, output=None):
        slots = list(api.get_material_expression_input_names(dest))
        pins = list(api.get_material_expression_output_names(src))
        pin = output if output is not None else str(pins[0])
        require(api.connect_material_expressions(src, pin, dest, str(slots[slot])),
                f"Could not connect {src.get_name()}.{pin} to {dest.get_name()} {slots}")

    uv = expression("TextureCoordinate", coordinate_index=1, u_tiling=2.0, v_tiling=0.5)
    offset = expression("Constant2Vector", r=0.125, g=-0.25)
    shift = expression("Add")
    wire(uv, shift, 0)
    wire(offset, shift, 1)
    sample = expression("TextureSampleParameter2D", parameter_name="PaintMap", texture=default)
    wire(shift, sample, 0)
    colour = expression("VectorParameter", parameter_name="Paint", default_value=u.LinearColor(.3,.4,.5,1.0))
    tint = [.06, .3, .76]
    add = [.01, .02, .03]
    accent = expression("Constant3Vector", constant=u.LinearColor(*tint, 1.0))
    blend = expression("LinearInterpolate")
    wire(colour, blend, 0)
    wire(accent, blend, 1)
    wire(sample, blend, 2, "A")
    gain = expression("ScalarParameter", parameter_name="Gain", default_value=.7)
    scaled = expression("Multiply")
    wire(blend, scaled, 0)
    wire(gain, scaled, 1)
    offset_colour = expression("Constant3Vector", constant=u.LinearColor(*add, 1.0))
    expr = expression("Add")
    wire(scaled, expr, 0)
    wire(offset_colour, expr, 1)
    require(api.connect_material_property(expr, "", u.MaterialProperty.MP_BASE_COLOR),
            "Failed to connect base colour")
    print("SW_TRANSIENT_CONNECTED", root.get_path_name())

    instances = []
    for name, gain_value, colour_value, tex in (
        ("SWAmber", .6, [.8, .25, .02], first),
        ("SWTeal", 1.2, [.015, .37, .51], second),
    ):
        instance = u.MaterialInstanceConstant(name=name)
        require("Transient" in instance.get_path_name(), "Instance must be transient")
        api.set_material_instance_parent(instance, root)
        api.set_material_instance_scalar_parameter_value(instance, "Gain", gain_value)
        api.set_material_instance_vector_parameter_value(instance, "Paint", u.LinearColor(*colour_value, 1.0))
        api.set_material_instance_texture_parameter_value(instance, "PaintMap", tex)
        instances.append((instance, gain_value, colour_value, exporter["asset"](tex)))
    print("SW_TRANSIENT_OVERRIDES", [len(exporter["Materials"].resolve(o)[1]) for o, *_ in instances])

    owner = exporter["Materials"](stage, set())
    rerun = exporter["Materials"](stage, set())
    cases = {}
    for instance, gain_value, colour_value, tex in instances:
        key = exporter["asset"](instance)
        value = owner.convert(instance)
        record = owner.records[key]
        again = rerun.convert(instance)
        require(record == rerun.records[key] and value == again, "Repeated conversion differs")
        cases[key] = dict(expected=dict(gain=gain_value, paint=colour_value, tex=tex),
                          source=record, material=value)
    published = list((content / bucket).rglob("*.uasset"))
    result = dict(sourceImages=inputs, cases=cases, textureSources=owner.sources,
                  tints=dict(accent=tint, add=add), warnings=sorted(owner.warnings),
                  engine=u.SystemLibrary.get_engine_version(),
                  deterministic=owner.sources == rerun.sources, savedAssets=len(published))
    (dest / "probe.json").write_text(json.dumps(result, indent=2, allow_nan=False))
    require(not published, "Texture import unexpectedly saved an asset")
    require(result["deterministic"], "Repeated image digest differs")
    for record in owner.records.values():
        require(record["properties"]["BASE_COLOR"]["status"] == "baked",
                f"Not baked. Warnings {result['warnings']}")
    require(len(owner.sources) == 2, "Expected two generated textures")
    print("SW_TRANSIENT_COMPLETE", len(cases), "instances", len(owner.sources), "bakes",
          len(owner.warnings), "warnings", len(published), "saved assets")


if __name__ == "__main__":
    run()
