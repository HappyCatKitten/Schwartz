"""Bundle the four local Schwartz physics examples into a standalone player."""

import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("vehicles", "radial", "fracture", "cloth"):
        parser.add_argument(key, type=Path, help=f"Converted {key} project directory")
    parser.add_argument("--out", type=Path, required=True, help="New HTML file")
    args = parser.parse_args()
    projects = (args.vehicles, args.radial, args.fracture, args.cloth)
    pages = [(project / "dist/index.html").read_text(encoding="utf-8") for project in projects]
    template = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    embedded = json.dumps(pages, ensure_ascii=True).replace("<", r"\u003c")
    with args.out.open("x", encoding="utf-8") as output:
        output.write(template.replace("__PAGES__", embedded))


if __name__ == "__main__":
    main()
