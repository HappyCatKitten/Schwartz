"""Build the offline Lightwell lab, including its on-device GPU test."""
import argparse
from base64 import b64encode
import gzip
from pathlib import Path
import re
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
GALLERY = HERE.parent / "showcase" / "gallery"


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def encode(path, compress=False):
    data = path.read_bytes()
    if compress:
        data = gzip.compress(data, compresslevel=6, mtime=0)
    return b64encode(data).decode("ascii")


def build(folder):
    run("cargo", "run", "--release", "--features", "levels", "--example", "card_room", "--", folder)
    for name in ("open", "closed"):
        run("cargo", "run", "--release", "--example", "surface_cards",
            "--features", "radiance,surfaces,levels", "--", folder / f"{name}.scw", "-",
            folder / f"{name}.bin", "--center", "0", "1.875", ".875",
            "--dims", "144", "80", "104", "--pitch", ".0625")
    run(sys.executable, "build.py", "--compact", "--modules", "surface_cache,reflections",
        "--level", folder / "open.scw", "--sdk-only", "--sdk", folder / "sdk.mjs")


def package(folder, output):
    # The SDK already embeds the starting level. The second level and both
    # captures use its existing gzip decoder, including on file:// URLs.
    style = (HERE / "lab.css").read_text()
    for font in sorted((GALLERY / "fonts").glob("*.woff2")):
        style = style.replace(f"url({font.name})", f"url(data:font/woff2;base64,{encode(font)})")
    for license_file in sorted((GALLERY / "fonts").glob("*LICENSE.txt")):
        style += "\n/*\n" + license_file.read_text() + "\n*/"
    tests = (ROOT / "tests" / "card_room.mjs").read_text()
    adapter = 'import {actors} from "../web/actors.mjs";'
    if tests.count(adapter) != 1:
        raise ValueError("Check the actor import in card_room.mjs")
    scripts = [
        (folder / "sdk.mjs").read_text(),
        (ROOT / "web" / "actors.mjs").read_text(),
        tests.replace(adapter, ""),
        'const captureData = ["' + '","'.join(encode(folder / name, True) for name in
                                                 ("open.bin", "closed.scw", "closed.bin")) + '"];',
        (HERE / "lab.js").read_text(),
    ]
    values = {
        "STYLE": style,
        "ICON": "data:image/svg+xml;base64," + encode(GALLERY / "mark.svg"),
        "SCRIPT": re.sub(r"</script", lambda _: "<\\/script", "\n".join(scripts), flags=re.I),
    }
    template = (HERE / "lab.html").read_text()
    page = re.sub(r"%([A-Z]+)%", lambda match: values[match[1]], template)
    output.parent.mkdir(exist_ok=True, parents=True)
    output.write_text(page)
    print(f"Lightwell  {output}  {output.stat().st_size:,} bytes")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", nargs="?", type=Path, default=ROOT / "dist/card-room/index.html")
    args = cli.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        build(work)
        package(work, args.output)
