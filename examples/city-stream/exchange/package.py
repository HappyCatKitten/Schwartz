"""Install the Exchange HTTP player and optionally bundle a self-contained HTML file."""

import argparse
import base64
import json
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
MARKER = '<script type="module" src="./player.mjs"></script>'
IMPORTS = 'import {createEngine} from "./engine.mjs";\nimport {makeFleet} from "./fleet.mjs";\n'


def package(folder: Path, output: Path | None = None):
    meta = json.loads((folder / "report.json").read_text(encoding="utf-8"))
    archive = folder / "city.sccity"
    atlas = folder / "ref.scre"
    if meta.get("fixture") != "exchange" or meta.get("bytes") != archive.stat().st_size:
        raise ValueError("Expected the Exchange district and its matching report.")
    if not atlas.is_file() or not (folder / "engine.mjs").is_file():
        raise ValueError("Build the engine and bake the reflection volume first.")
    for name in ("fleet.mjs", "player.mjs", "index.html"):
        shutil.copyfile(HERE / name, folder / name)
    if output is None:
        return
    if archive.stat().st_size + atlas.stat().st_size > 64 << 20:
        raise ValueError("Use HTTP Range to serve large districts.")
    template = (HERE / "index.html").read_text(encoding="utf-8")
    engine = (folder / "engine.mjs").read_text(encoding="utf-8")
    entry = (HERE / "player.mjs").read_text(encoding="utf-8")
    fleet = (HERE / "fleet.mjs").read_text(encoding="utf-8")
    if (
        template.count(MARKER) != 1
        or not entry.startswith(IMPORTS)
        or "class PageSource" not in engine
        or "function decodeBytes" not in engine
        or "setCityInstances" not in engine
        or fleet.count("export function makeFleet") != 1
    ):
        raise ValueError(
            "The SDK or the player does not have the expected Exchange entry points."
        )
    report = json.dumps(
        meta, allow_nan=False, ensure_ascii=True, separators=(",", ":")
    ).replace("<", "\\u003c")

    def encode(path):
        return base64.b64encode(path.read_bytes()).decode("ascii")

    # Keep the archive in PageSource so a file URL exercises the identical city
    # streamer. The reflection volume is small and always resident in this scene.
    setup = (
        f"const packedCity={{report:{report},source:PageSource.embedded('{encode(archive)}'),"
        f"ref:decodeBytes('{encode(atlas)}')}};"
    )
    code = "\n".join(
        (
            engine,
            ";(()=>{",
            setup,
            fleet.replace("export function makeFleet", "function makeFleet"),
            entry[len(IMPORTS) :],
            "})();",
        )
    )
    if "</script" in code.lower():
        raise ValueError("Unexpected closing script tag in player.")
    with output.open("x", encoding="utf-8") as file:
        file.write(
            template.replace(MARKER, '<script type="module">\n' + code + "\n</script>")
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("output", type=Path, nargs="?")
    args = parser.parse_args()
    package(args.folder, args.output)
    print(args.output or args.folder / "index.html")
