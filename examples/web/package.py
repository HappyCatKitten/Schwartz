#!/usr/bin/env python3
"""Ship the Wave Machine example as a single offline page."""
from pathlib import Path
import argparse
import re

HERE = Path(__file__).parent.resolve()
ROOT = HERE.parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--sdk", type=Path, default=HERE / "game.mjs")
parser.add_argument("--out", type=Path, default=ROOT / "dist/Wave Machine.html")
args = parser.parse_args()
inputs = [HERE / "index.html", args.sdk, ROOT / "web/actors.mjs", HERE / "wave.mjs"]
html, sdk, actors, wave = (p.read_text(encoding="utf-8") for p in inputs)
if args.out.resolve() in (p.resolve() for p in inputs):
    parser.error("Choose a destination different from the example sources")
code = "\n".join([sdk, actors, wave])
if "</script" in code.lower():
    parser.error("Unexpected script tag in JavaScript")
html = re.sub(r'^import \{(actors|waveMachine)} from .+?;$', '', html, flags=re.MULTILINE)
html, count = re.subn(r'    const \{createEngine} = await import.*?\n    \}\);', '', html, flags=re.DOTALL)
if count != 1:
    parser.error("The example's imports have changed")
html = html.replace('<script type="module">', '<script type="module">\n' + code)
args.out.parent.mkdir(parents=True, exist_ok=True)
args.out.write_text(html, encoding="utf-8", newline="\n")
print(f"{args.out}  {args.out.stat().st_size:,} bytes")
