"""Build the original Afterimage station and its offline WebGPU/WebGL 2 player."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

BASE = Path(__file__).resolve().parent
ROOT = BASE.parents[1]
MODULES = ("hierarchical_reflections,cinematic,indirect,exposure,coatings,"
           "rect_lights,volumetrics,contact_shadows,finishes")


def bundle(work):
    env = os.environ.copy()
    target = Path(env.get("CARGO_TARGET_DIR", work / "target")).resolve()
    env["CARGO_TARGET_DIR"] = str(target)

    def run(*cmd):
        subprocess.run(cmd, check=True, cwd=ROOT, env=env)

    # Keep the host-only authoring program out of the Wasm module. Its only
    # dependency is the project's own library, built with the level writer.
    generator = work / ("station.exe" if os.name == "nt" else "station")
    level, sdk = work / "station.scw", work / "sdk.mjs"
    run("cargo", "build", "--locked", "--release", "--lib", "--features", "levels")
    run("rustc", "--edition=2021", "-Copt-level=2", "-Cpanic=abort", "--extern",
        f"schwartz={target / 'release' / 'libschwartz.rlib'}",
        BASE / "generate.rs", "-o", generator)
    run(generator, level)
    run(sys.executable, ROOT / "build.py", "--modules", MODULES, "--compact",
        "--level", level, "--sdk-only", "--sdk", sdk)
    script = "\n".join(f.read_text(encoding="utf-8") for f in (sdk, BASE / "player.js"))
    script = re.sub("</script", lambda _: "<\\/script", script, flags=re.I)
    return (BASE / "film.html").read_text(encoding="utf-8").replace("%PLAYER%", script)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    if args.output.suffix.lower() != ".html" or args.output.resolve() == BASE / "film.html":
        cli.error("Choose an .html path distinct from the template")
    with tempfile.TemporaryDirectory(prefix="afterimage-") as work:
        page = bundle(Path(work))
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(page, encoding="utf-8")
    print(args.output, f"{args.output.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
