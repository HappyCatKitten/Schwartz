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


def build(folder, *, backend="webgl2"):
    run("cargo", "run", "--release", "--features", "levels", "--example", "card_room", "--", folder, "--exhibit")
    for room in ("open", "armillary"):
        run("cargo", "run", "--release", "--example", "surface_cards",
            "--features", "radiance,surfaces,levels", "--", folder / (room + ".scw"), "-",
            folder / (room + ".bin"), "--center", "0", "1.875", ".875",
            "--dims", "144", "80", "104", "--pitch", ".0625")
    modules = "card_occluders,card_guides,adaptive_probes,radiosity,reflections,taa,bloom"
    if backend != "webgl2":
        modules += ",render_graph,transport_links"
    run(sys.executable, "build.py", "--compact", "--modules", modules,
        "--level", folder / "open.scw", "--sdk-only", "--sdk", folder / "sdk.mjs")


def checks(name):
    source = (ROOT / "tests" / name).read_text()
    adapter = 'import {actors} from "../web/actors.mjs";'
    if source.count(adapter) != 1:
        raise ValueError(f"Check the actor import in {name}")
    return source.replace(adapter, "")


def package(folder, output, *, backend="webgl2"):
    # Each exhibit needs one material capture for the entire shutter travel.
    style = (HERE / "lab.css").read_text()
    for font in sorted((GALLERY / "fonts").glob("*.woff2")):
        style = style.replace(f"url({font.name})", f"url(data:font/woff2;base64,{encode(font)})")
    for license_file in sorted((GALLERY / "fonts").glob("*LICENSE.txt")):
        style += "\n/*\n" + license_file.read_text() + "\n*/"
    tests = []
    if backend != "webgpu":
        tests.append(checks("card_room.mjs"))
    if backend != "webgl2":
        tests.append(checks("card_gpu.mjs"))
    lab = (HERE / "lab.js").read_text()
    if backend == "webgpu":
        # This profile tests WebGPU explicitly. Never silently run the
        # WebGL renderer on a device with no compatible WebGPU adapter.
        lab = ('((createEngine, verifyCardRoom) => {\n' + lab +
               '\n})(canvas => createEngine(canvas, 0, {backend:"webgpu"}), verifyCardGpu);')
    elif backend == "auto":
        # Inspect the backend actually chosen by the SDK. The dedicated
        # test then explicitly requests the same backend on its own canvas.
        lab = ("""let runChecks;
async function openLab(canvas) {
    const backend = new URLSearchParams(location.search).get("backend");
    const active = await createEngine(canvas, 0,
        {backend:["webgpu","webgl2"].includes(backend) ? backend : "auto"});
    runChecks = active.backend === "webgpu" ? verifyCardGpu : verifyCardRoom;
    return active;
}
((createEngine, verifyCardRoom) => {
""" + lab + """
})(openLab, (_, rooms, options) => runChecks({createEngine}, rooms, options));""")
    scripts = [
        (folder / "sdk.mjs").read_text(),
        (ROOT / "web" / "actors.mjs").read_text(),
        (HERE / "rails.mjs").read_text(),
        (HERE / "sweep.mjs").read_text(),
        *tests,
        'const captureData = "' + encode(folder / "open.bin", True) + '";',
        'const globeLevel = "' + encode(folder / "armillary.scw", True) + '";',
        'const globeCards = "' + encode(folder / "armillary.bin", True) + '";',
        lab,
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
    cli.add_argument("output", nargs="?", type=Path)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--webgpu", dest="backend", action="store_const", const="webgpu",
                      help="Require WebGPU and include its render checks")
    mode.add_argument("--auto", dest="backend", action="store_const", const="auto",
                      help="Prefer hardware WebGPU with WebGL 2 fallback")
    cli.set_defaults(backend="webgl2")
    args = cli.parse_args()
    filename = "index.html" if args.backend == "webgl2" else args.backend + ".html"
    output = args.output or ROOT / "dist/card-room" / filename
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        build(work, backend=args.backend)
        package(work, output, backend=args.backend)
