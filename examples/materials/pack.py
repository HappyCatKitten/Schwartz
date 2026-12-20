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


def bundle(folder):
    graph = folder / "comparison.json"
    graph.write_text(json.dumps(comparison()), encoding="utf-8")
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
    return re.sub(r"%([A-Z]+)%", lambda match: values[match[1]], template)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    output = args.output.resolve()
    if output.suffix.lower() != ".html" or output == HERE / "film.html":
        cli.error("Choose an .html path distinct from the template")
    with tempfile.TemporaryDirectory(prefix="dynamo-") as directory:
        page = bundle(Path(directory))
    output.parent.mkdir(exist_ok=True, parents=True)
    output.write_text(page, encoding="utf-8")
    print(output, f"{output.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
