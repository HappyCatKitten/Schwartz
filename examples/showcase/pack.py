"""Make a self-contained, network-free Schwartz film from a cooked stage."""
import argparse
import base64
import gzip
import html
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent


def inline(data):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False).replace("<", "\\u003c")


def reflection_files(cooked, meta):
    """Include both light rigs offline. The hosted player only requests one."""
    maps = {}
    for light in ("night", "day"):
        path = cooked / "reflections" / (light + ".scre")
        if not path.is_file():
            continue
        if not path.resolve().is_relative_to(cooked.resolve()):
            raise ValueError("Invalid reflection map path")
        maps[light] = gzip.compress(path.read_bytes(), compresslevel=6, mtime=0)
    if maps:
        if len(maps) != 2:
            raise ValueError("Provide both day.scre and night.scre in reflections/")
        meta["reflections"] = True
    return maps


def package(source, cooked, player, destination, compact=False, geometry=False):
    meta = json.loads((cooked / "meta.json").read_text())
    pack = json.loads((cooked / "pack.json").read_text())
    title = meta["title"]
    resources = [layer[key] for key in "abc" for layer in pack["layers"]]
    resources += pack["images"] + pack["lightmaps"] + pack.get("auxiliary", [])
    blobs = {}
    settings = {}
    if geometry:
        from geometry import split
        models = []
        for slot, path in split(cooked, meta).items():
            key = f"geometry/{slot}.scmesh"
            models.append(dict(slot=slot, file=key))
            blobs[key] = base64.b64encode(gzip.compress(path.read_bytes(), compresslevel=7, mtime=0)).decode()
        meta["detail"] = [row for row in meta["detail"] if not row.get("residentOnly")]
        settings["geometry"] = dict(mode="stream", models=models)
    for light, data in reflection_files(cooked, meta).items():
        blobs[light + ".scre"] = base64.b64encode(data).decode()
    for key in resources:
        path = (source / key).resolve()
        if not path.is_relative_to(source.resolve()):
            raise ValueError(f"Outside the project directory: {key}")
        if compact and (path.parent / "compact" / path.name).is_file():
            path = path.parent / "compact" / path.name
        blobs[key] = base64.b64encode(path.read_bytes()).decode()
    detail = [row["file"] for row in meta.get("detail", []) if not compact or row["tier"] == 1]
    for key in meta.get("streams", []) + detail:
        path = (cooked / key).resolve()
        if not path.is_relative_to(cooked.resolve()):
            raise ValueError("Invalid instance stream")
        blobs[key] = base64.b64encode(gzip.compress(path.read_bytes(), compresslevel=7, mtime=0)).decode()
    entry = [cooked / "sdk.mjs", HERE / "score.js", player, HERE / "player.js"]
    if "surfaceCache" in meta and "setSurfaceCache(" not in entry[0].read_text():
        raise ValueError("Rebuild the Lower Sector SDK with surface_cache")
    if geometry:
        if "mountDetailGeometry(" not in (cooked / "sdk.mjs").read_text():
            raise ValueError("Rebuild the Cove SDK with --geometry first")
        entry.insert(-1, HERE / "mesh_pages.js")
    if destination.resolve() in {file.resolve() for file in entry}:
        raise ValueError("Choose an output path distinct from the sources")
    module = "\n".join(f.read_text() for f in entry)
    module = re.sub("</script", lambda _: "<\\/script", module, flags=re.I)
    page = (HERE / "film.html").read_text()
    page = page.replace("%TITLE%",html.escape(title)).replace("%CODE%",module)
    page = page.replace("%CREDIT%",html.escape(meta["source"]))
    page = page.replace("%STAGE%",inline({"meta":meta,"pack":pack,"blobs":blobs,"compact":compact,**settings}))
    destination.parent.mkdir(exist_ok=True, parents=True)
    destination.write_text(page, encoding="utf-8")
    print(destination, f"{destination.stat().st_size:,} bytes")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("cooked", type=Path)
    cli.add_argument("player", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--compact", action="store_true", help="Prefer the optional smaller texture variants")
    cli.add_argument("--geometry", action="store_true", help="Embed near geometry as local mesh pages")
    args = cli.parse_args()
    package(args.source, args.cooked, args.player, args.output, args.compact, args.geometry)
