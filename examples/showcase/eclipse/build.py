"""Package the optional, self-contained Eclipse reflection viewer."""
import argparse
import base64
import gzip
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FEATURES = "webgpu,surface_cache,triangle_trace,reflections,levels,finishes,bloom"


def command(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def compress(file):
    return base64.b64encode(gzip.compress(file.read_bytes(), compresslevel=9, mtime=0)).decode()


def fallback(file):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", file, "-frames:v", "1",
        "-vf", "scale=1440:810:flags=lanczos", "-pix_fmt", "yuv420p",
        "-c:v", "libwebp", "-quality", "94", "-f", "webp", "pipe:1",
    ])
    return "data:image/webp;base64," + base64.b64encode(raw).decode()


def package(sdk, cooked, frames, dest):
    files = ("eclipse.scw", "mechanism.bin", "eclipse.bin", "hall.bin")
    bundle = {key: compress(cooked / key) for key in files}
    bundle["sdk"] = compress(sdk)
    for name in ("before", "after"):
        bundle[name] = fallback(frames / (name + "-hall.png"))
    html = (HERE / "viewer.html").read_text()
    html = html.replace("@@CSS@@", (HERE / "viewer.css").read_text())
    html = html.replace("@@SCRIPT@@", (HERE / "viewer.js").read_text())
    html = html.replace("@@FILES@@", json.dumps(bundle, separators=(",", ":")))
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(html)
    print(dest, dest.stat().st_size, "bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "dist/Eclipse.html")
    parser.add_argument("--sdk", type=Path, help="Reuse a compiled Eclipse SDK")
    parser.add_argument("--assets", type=Path, help="Reuse the Rust cook")
    parser.add_argument("--frames", type=Path, help="Use verified frames from tests/showcase/eclipse.mjs")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        scratch = Path(work)
        sdk = args.sdk.resolve() if args.sdk else scratch / "eclipse.mjs"
        assets = args.assets.resolve() if args.assets else scratch / "cooked"
        frames = args.frames.resolve() if args.frames else scratch / "frames"
        if not args.assets:
            command("cargo", "run", "--release", "--no-default-features", "--features",
                    "radiance,surfaces,levels", "--example", "eclipse", "--", assets)
        if not args.sdk:
            command(sys.executable, "build.py", "--compact", "--modules", FEATURES,
                    "--sdk", sdk, "--sdk-only")
        if not args.frames:
            command("node", "tests/showcase/eclipse.mjs", "--hardware", "--sdk", sdk,
                    "--assets", assets, "--out", frames, "--width", "1920")
        # Free motion can expose the wall used only by the shadow test.
        tour = scratch / "tour"
        command("cargo", "run", "--release", "--no-default-features", "--features",
                "radiance,surfaces,levels", "--example", "eclipse", "--", tour, "--tour")
        package(sdk, tour, frames, args.out)


if __name__ == "__main__":
    main()
