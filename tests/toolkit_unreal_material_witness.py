"""Generate a CPU-only before/after pair for the static material bake path."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct

from PIL import Image

if __package__:
    from . import toolkit_unreal_materials as t
else:
    import toolkit_unreal_materials as t


WIDTH, HEIGHT = 512, 288
STEEL = (.075, .155, .211)
PAINT = (.972, .439, .018)
AMBIENT = (.006, .011, .014)
BOLTS = ((22, 27), (489, 27), (22, 260), (489, 260),
         (44, 78), (467, 78), (44, 209), (467, 209))
# The archived pre-translator conversion of this fixture returned these
# factors and omitted the texture. Verify the retained direct path below.
BASELINE = "57766ff36ea474a8a5c3922ca90ef07db2334319"
PREVIOUS = dict(baseColorFactor=[0.5, 0.5, 0.5, 1.0], metallicFactor=0.0, roughnessFactor=0.5)


def mask(x, y):
    """The red plane masks the paint. The green plane modulates the blend."""
    i, j = x % 64, y % 48
    noise = ((x * 2654435761 ^ y * 8393) ^ (x+17) * (y*8713+7)) % 101
    edge = min(x, y, WIDTH-x-1, HEIGHT-y-1)
    m = 0
    shade = .29 + .34*x/WIDTH + .24*math.sin(y*.055+x*.007)**2
    if 55 <= y < 233 and 18 <= x < 494:
        shade = .17 + .31*(1-math.cos((y-53)*.035)) + .074*math.sin(x*.068)
        if (x+y*.6) % 88 < 40:
            m = 1
        rim = min(x-18, 493-x, y-55, 232-y)
        if rim < 4:
            shade = .026
        elif rim < 6:
            shade = .96
        if y in (95, 192):
            shade = .16
        if y in (96, 193):
            shade = .99
        if 62 < y < 225 and 30 < x < 482 and min(y-62, 225-y, x-30, 481-x) < 2:
            m, shade = .9, .86
    elif (i < 2 or j < 2) and edge > 9:
        shade = .045
    elif i == 2 or j == 2:
        shade = .79
    if 39 < x < 475 and (16 < y < 43 or 245 < y < 270) and 2 <= x % 16 < 12:
        if y < 37 or y > 251:
            shade = .025 if x % 16 != 2 else .99
        if 104 < x < 184 or 328 < x < 408:
            m, shade = 1, .89
    if edge < 3:
        shade = .022
    elif edge == 4:
        shade = .97
    elif edge == 6:
        shade = .22
    for a, b in BOLTS:
        u, v = x-a, y-b
        if abs(u) > 14 or abs(v) > 14:
            continue
        r = math.hypot(u, v)
        if r < 13:
            m, shade = 0, .04
            if r > 11:
                shade = .5 + .5*math.sin(math.atan2(u, v))
            if abs(u) < 8 and abs(v)+abs(u)*.6 < 9:
                shade = .54 + .029*u - .015*v
                if abs(u-v) < 2:
                    shade = .06
        break
    if noise < 4:
        shade *= .46
    if noise == 0 and 62 < y < 225:
        m = 0
    shade = max(.01, min(1, shade+.12*(noise/101-.5)))
    return round(m*255), round(shade*255), 0, 255


def quantize(x):
    return round(255 * (1.055*x**(1/2.4)-.055 if x > .0031308 else 12.92*x))


def witness(out):
    (out / "textures").mkdir(exist_ok=True, parents=True)
    rows = [[mask(x, y) for x in range(WIDTH)] for y in range(HEIGHT)]
    texture = t.texture("Fixture/PaintMask", rows)
    source = t.sample(texture, t.node("TextureCoordinate", u_tiling=1, v_tiling=1))
    weight = t.node("ComponentMask", source, r=True)
    blend = t.node("LinearInterpolate", t.vec(*STEEL), t.vec(*PAINT), weight)
    value = t.node("Multiply", blend, t.node("ComponentMask", source, g=True))
    obj = t.material(BASE_COLOR=t.node("Add", value, t.vec(*AMBIENT)))
    obj.path = "/Game/Fixture/StripePanel"

    old = t.exporter["Materials"](out, set())
    try:
        old.channel(obj, {}, "BASE_COLOR", extras={})
    except ValueError as exc:
        if str(exc) != "MaterialExpressionAdd":
            raise
        warning = f"{obj.path} omitted BASE_COLOR: {exc}"
    else:
        raise AssertionError("The direct path no longer rejects this fixture. Check the baseline.")
    grey = tuple(quantize(q) for q in PREVIOUS["baseColorFactor"][:3])
    Image.new("RGB", (WIDTH, HEIGHT), grey).save(out / "before.png")

    new = t.exporter["Materials"](out, set())
    after = new.convert(obj)["pbrMetallicRoughness"]
    record = new.records[obj.path]
    if record["properties"]["BASE_COLOR"]["status"] != "baked" or new.warnings:
        raise AssertionError((record, new.warnings))
    source = out / after["baseColorTexture"]["uri"]
    (out / "after.png").write_bytes(source.read_bytes())
    with Image.open(source) as image:
        if image.size != (WIDTH, HEIGHT):
            raise AssertionError(image.size)
        pixels = image.convert("RGB").tobytes()

    # Evaluate a closed form independently from the translator's DAG.
    changed = max_error = non_exact = 0
    for i, pixel in enumerate(struct.iter_unpack("3B", pixels)):
        a, f, _, _ = rows[i//WIDTH][i % WIDTH]
        expected = tuple(quantize((s*(255-a)+p*a)*f/65025+v)
                         for s, p, v in zip(STEEL, PAINT, AMBIENT))
        error = max(abs(x-y) for x, y in zip(pixel, expected))
        changed += pixel != grey
        max_error = max(max_error, error)
        non_exact += error != 0
    if max_error > 1:
        raise AssertionError(f"8-bit channel error exceeds tolerance ({max_error})")
    info = dict(
        kind="Synthetic CPU base-colour diagnostic. No scene lighting or UE reference capture.",
        source="Static Add(Multiply(Lerp(steel, paint, ComponentMask(R)), ComponentMask(G)), ambient)",
        dimensions=[WIDTH, HEIGHT],
        before=dict(baseline=BASELINE, material=PREVIOUS, warnings=[warning]),
        after=dict(material=after, source=record, warnings=sorted(new.warnings)),
        validation=dict(checkedPixels=WIDTH*HEIGHT, changedPixels=changed,
                        maxAbsoluteChannelError8bit=max_error, nonExactPixels=non_exact),
        sha256={k: hashlib.sha256((out / k).read_bytes()).hexdigest()
                for k in ("before.png", "after.png")},
    )
    (out / "result.json").write_text(json.dumps(info, indent=2)+"\n")
    return info


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="directory for the comparison and JSON")
    print(witness(parser.parse_args().destination)["validation"])
