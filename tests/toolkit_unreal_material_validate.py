"""Verify the transient UE graph from the generated source bytes. CPU only."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct

from PIL import Image


def quantize(x):
    y = max(0, min(1, x))
    return round(255 * (12.92*y if y <= .0031308 else 1.055*y**(1/2.4)-.055))


def check(ok, *message):
    if not ok:
        raise ValueError(message)


def verify_file(root, relative, digest):
    path = (root / relative).resolve()
    check(path.is_relative_to(root.resolve()) and path.suffix == ".png", "Invalid image path")
    check(hashlib.sha256(path.read_bytes()).hexdigest() == digest, relative)
    return path


def validate(dest):
    report = json.loads((dest / "probe.json").read_text())
    check(not report["warnings"], report["warnings"])
    check(len(report["cases"]) == 2, "Wrong case count")
    check(len(report["textureSources"]) == 2, "Wrong bake count")
    check(report["deterministic"] and report["savedAssets"] == 0, "Side effects or unstable rerun")
    checks = []
    observed = set()
    for name, gain, paint, mask in (
        ("SWAmber", .6, [.8, .25, .02], "SWFirst"),
        ("SWTeal", 1.2, [.015, .37, .51], "SWSecond"),
    ):
        key = "/Engine/Transient." + name
        tex = "/Game/SchwartzMaterialProbe/" + mask
        case = report["cases"][key]
        source = case["source"]
        base = source["properties"]["BASE_COLOR"]
        overrides = source["overrides"]
        check(source["root"] == source["parent"] == "/Engine/Transient.SWParent", source)
        check(source["asset"] == key, source)
        check(base["node"] == "Add" and base["status"] == "baked", base)
        check(overrides["texture"] == dict(PaintMap=tex), overrides)
        check(math.isclose(overrides["scalar"]["Gain"], gain, rel_tol=1e-6), overrides)
        check(all(math.isclose(x, y, rel_tol=1e-6) for x, y in
                  zip(overrides["vector"]["Paint"], [*paint, 1], strict=True)), overrides)
        check(base["textures"] == [tex], base)
        ref = case["material"]["pbrMetallicRoughness"]["baseColorTexture"]
        check(ref["texCoord"] == 1, ref)
        check(ref["extensions"]["KHR_texture_transform"] == dict(scale=[2, .5], offset=[.125, -.25]), ref)
        check(base["images"] == [ref["uri"]], base)
        meta = report["textureSources"][ref["uri"]]
        check(meta["asset"] == key and meta["sourceAssets"] == base["textures"], meta)
        check(meta["bake"] == "base" and meta["srgb"], meta)
        image = verify_file(dest / "glb", ref["uri"], meta["sha256"])
        observed.add(meta["sha256"])
        data = report["sourceImages"][tex]
        raw = verify_file(dest, data["file"], data["sha256"])
        with Image.open(raw) as f, Image.open(image) as g:
            check(f.size == g.size == (16, 16), f.size, g.size)
            alpha = f.convert("RGBA").getchannel("A").tobytes()
            pixels = g.convert("RGBA").tobytes()
        maximum = diff = 0
        for value, pixel in zip(alpha, struct.iter_unpack("4B", pixels), strict=True):
            rgb = [quantize(((255-value)*a + value*b)/255*gain+c)
                   for a, b, c in zip(paint, [.06, .3, .76], [.01, .02, .03])]
            error = max(abs(x-y) for x, y in zip([*rgb, 255], pixel))
            maximum = max(maximum, error)
            diff += error != 0
        checks.append(dict(instance=key, texture=tex, sha256=meta["sha256"],
                           checkedPixels=len(alpha), maximumError=maximum, differentPixels=diff))
        check(maximum <= 1, checks[-1])
    check(len(observed) == 2, "Both overrides generated identical pixels")
    result = dict(engine=report["engine"], cases=checks, deterministic=report["deterministic"],
                  savedAssets=report["savedAssets"], warnings=report["warnings"])
    (dest / "validation.json").write_text(json.dumps(result, indent=2)+"\n")
    return result


def summary(result):
    version = result["engine"].partition("-")[0]
    check(all(part.isdigit() for part in version.split(".")), "Unexpected editor version")
    return dict(
        engine=version, mode="Transient editor expressions and CPU evaluation",
        properties=["Gain", "Paint", "PaintMap"],
        uv=dict(texCoord=1, scale=[2, .5], offset=[.125, -.25]),
        cases=[dict(row, instance=row["instance"].split(".")[-1], texture=row["texture"].split("/")[-1])
               for row in result["cases"]],
        deterministic=result["deterministic"], savedAssets=result["savedAssets"],
        materialWarnings=len(result["warnings"]),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="commandlet output directory")
    parser.add_argument("--public", type=Path, help="write a path-free summary")
    args = parser.parse_args()
    public = json.dumps(summary(validate(args.directory)), indent=2)
    if args.public:
        args.public.write_text(public+"\n")
    print(public)
