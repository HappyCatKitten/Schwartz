#!/usr/bin/env python3
"""Bundle a small trusted, locally built city player for double-click testing."""

import argparse
import base64
import json
from pathlib import Path


def standalone(folder, output):
    # This variant transports the entire archive as HTML. PageSource still
    # decodes only the requested segments. Use HTTP Range for large archives.
    city = folder / "city.sccity"
    if city.stat().st_size > 64 << 20:
        raise ValueError("Use the HTTP player for archives over 64 MiB.")
    template = (folder / "index.html").read_text(encoding="utf-8")
    engine = (folder / "engine.mjs").read_text(encoding="utf-8")
    entry = (folder / "flight.mjs").read_text(encoding="utf-8")
    marker = '<script type="module" src="./flight.mjs"></script>'
    header = 'import {createEngine} from "./engine.mjs";'
    if template.count(marker) != 1 or not entry.startswith(header) or "class PageSource" not in engine:
        raise ValueError("Expected the Schwartz city flight player.")
    report = json.loads((folder / "report.json").read_text(encoding="utf-8"))
    report = json.dumps(report, allow_nan=False, ensure_ascii=True).replace("<", "\\u003c")
    encoded = base64.b64encode(city.read_bytes()).decode("ascii")
    setup = f"const packedCity={{report:{report},source:PageSource.embedded('{encoded}')}};"
    code = engine + "\n;(()=>{\n" + setup + "\n" + entry[len(header):] + "\n})();"
    if "</script" in code.lower():
        raise ValueError("Unexpected closing script tag in player.")
    with output.open("x", encoding="utf-8") as file:
        file.write(template.replace(marker, '<script type="module">\n' + code + '\n</script>'))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    standalone(args.folder, args.output)
    print(args.output)
