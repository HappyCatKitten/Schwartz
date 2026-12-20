"""Pack the interactive, offline Dynamo comparison with both graphics backends."""
import argparse
from base64 import b64encode
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FONTS = HERE.parent / "showcase/gallery/fonts"
MODULES = "webgpu,shadows,indirect,reflections,bloom,taa"


def comparison():
    """Add one selector to the stock six finishes without copying geometry.

    The generator has white actor tint, and all its authored finishes replace
    the vertex colour. This leaves tint.x free as an ordinary flat input.
    Gasket style 5 bypasses the graph and already uses the vertex colour.
    """
    graph = json.loads((HERE / "dynamo.json").read_text(encoding="utf-8"))
    plain = {"base": "vertex", "roughness": "roughness", "metallic": "metallic",
             "height": 0, "ao": 1, "emission": 0}
    for key, fields in graph["styles"].items():
        for label, result in fields.items():
            name = f"switch{key}_{label}"
            graph["nodes"][name] = ["mix", plain[label], result, "tint.x"]
            fields[label] = name
    return graph


def layered(showcase=False):
    """Keep the original graph and use the selector only on extra layers."""
    graph = comparison() if showcase else json.loads((HERE / "dynamo.json").read_text(encoding="utf-8"))
    # In the three-way player red controls base materials, green controls optics.
    selector = "tint.y" if showcase else "tint.x"
    nodes, styles = graph["nodes"], graph["styles"]
    nodes.update({
        # Combine three independent footprints so grime cannot repeat as
        # broad diagonal bands on curved stock.
        "faceUV": ["mul", "world.xy", [24, 13]],
        "sideUV": ["mul", "world.yz", [11, 27]],
        "topUV": ["mul", "world.xz", 43],
        "face": ["noise", "faceUV"],
        "side": ["noise", "sideUV"],
        "top": ["noise", "topUV"],
        "dust": ["mix", "face", "side", 0.48],
        "flakes": ["mix", "dust", "top", 0.22],
        "mask": ["smoothstep", 0.43, 0.78, "flakes"],
        "deposit": ["heightBlend", "mask", "grain", "oxide", 0.57],
        "weathered": ["mul", "deposit", selector],
        "patina": ["mul", "weathered", 0.36],
        "soot": ["mul", "weathered", 0.32],
        "pool": ["smoothstep", 0.26, 0.74, "oxide"],
        "water": ["mul", "pool", selector],
        "grainXY": ["vec2", "brush", "grain"],
        "slopes": ["sub", "grainXY", [0.5, 0.5]],
        "machining": ["mul", "slopes", [0.063, 0.024]],
        "detail": ["mul", "machining", selector],
        "brass": ["mul", selector, 0.72],
        "steel": ["mul", selector, -0.73],
        "lacquer": ["mul", selector, 0.61],
    })
    styles["16"].update(coat=selector, coatRoughness=0.16, wetness="water",
                        dirt="soot", dirtColor=[0.25, 0.19, 0.11])
    styles["17"].update(anisotropy="brass", direction=0.5, detailNormal="detail",
                        dirt="patina", dirtColor=[0.18, 0.28, 0.19])
    styles["18"].update(coat="lacquer", coatRoughness=0.19)
    styles["19"].update(anisotropy="steel", detailNormal="detail", dirt="soot")
    styles["21"].update(coat="lacquer", coatRoughness=0.23, dirt="patina",
                        dirtColor=[0.15, 0.11, 0.06], wetness="water")
    return graph


def bundle(folder, layers=False, showcase=False):
    graph = folder / "comparison.json"
    graph.write_text(json.dumps(layered(showcase) if layers or showcase else comparison()), encoding="utf-8")
    sdk = folder / "sdk.mjs"
    subprocess.run(["cargo", "run", "--locked", "--release", "--features", "levels",
                    "--example", "dynamo", "--", folder], cwd=ROOT, check=True)
    subprocess.run([sys.executable, "build.py", "--compact", "--modules", MODULES,
                    "--level", folder / "dynamo.scw", "--materials", graph, "--sdk-only", "--sdk", sdk],
                   cwd=ROOT, check=True)
    script = "\n".join(f.read_text(encoding="utf-8") for f in (sdk, HERE / "film.js"))
    values = {
        "FONT": b64encode((FONTS / "manrope-latin-wght-normal.woff2").read_bytes()).decode("ascii"),
        "LICENSE": (FONTS / "manrope-LICENSE.txt").read_text(encoding="utf-8"),
        "SCRIPT": re.sub(r"</script", lambda _: "<\\/script", script, flags=re.I),
    }
    template = (HERE / "film.html").read_text(encoding="utf-8")
    if not showcase:
        template = "".join(line for line in template.splitlines(True) if '<button id="layers"' not in line)
    if layers:
        template = (template.replace("Dynamo · Schwartz", "Dynamo · Layered surfaces · Schwartz")
                    .replace("Vertex colours (A)", "Original materials (A)")
                    .replace("Graph materials (B)", "Layered materials (B)")
                    .replace("</kbd>Base", "</kbd>Original").replace("</kbd>Graph", "</kbd>Layers"))
    return re.sub(r"%([A-Z]+)%", lambda match: values[match[1]], template)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--layers", action="store_true", help="Compare original and layered materials")
    mode.add_argument("--showcase", action="store_true", help="Select base, graph and layers in one player")
    args = cli.parse_args()
    output = args.output.resolve()
    if output.suffix.lower() != ".html" or output == HERE / "film.html":
        cli.error("Choose an .html path distinct from the template")
    with tempfile.TemporaryDirectory(prefix="dynamo-") as directory:
        page = bundle(Path(directory), args.layers, args.showcase)
    output.parent.mkdir(exist_ok=True, parents=True)
    output.write_text(page, encoding="utf-8")
    print(output, f"{output.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
