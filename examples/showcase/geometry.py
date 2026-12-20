"""Cook and verify virtual near tiers for the CC0 coastal rock scans.

Run with an existing Cove workspace after its near and cook stages. This
only writes under cooked/geometry. No source GLBs or materials are altered.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def local(root, name):
    path = (root / name).resolve()
    if not path.is_relative_to(root.resolve()):
        raise ValueError(f"Geometry path outside cooked stage: {name}")
    return path


def cook(work, graph=False, page_codec=False, sand=False, bounded=False):
    graph = graph or bounded
    lab, cooked = work / "lab", work / "cooked"
    near = read(lab / "near.json")
    # Match the custom model ordering from smugglers-cove/cook.py.
    art = [key for key in read(lab / "scene.json")["meshes"] if key.startswith("/Game/")]
    slots = {i for i, key in enumerate(art) if key in near and
             key.split("/")[-1].startswith(("SM_coastal_cliff_", "SM_coast_rocks_"))}
    if not slots:
        raise ValueError("No matching high-resolution cliff or rock scan. Run the Cove near stage first.")
    detail = read(cooked / "meta.json")["detail"]
    proxies = {}
    if sand:
        graph = page_codec = True
        sand_slots = {key.split("/")[-1]: i for i, key in enumerate(art) if key in near}
        try:
            sand01 = sand_slots["SM_sand_rocks_small_01"]
            sand04 = sand_slots["SM_sand_rocks_small_04"]
        except KeyError as e:
            raise ValueError("The sand option requires both Sand 01 and Sand 04 near scans") from e
        for slot in (sand01, sand04):
            medium = max((row for row in detail if row["tier"] == 1 and row["first"] <= slot),
                         key=lambda row: row["first"], default=None)
            if medium is None:
                raise ValueError(f"Missing medium detail for the sand fallback at slot {slot}")
            slots.add(slot)
            proxies[slot] = dict(slot=slot, row=medium, digest=digest(local(cooked, medium["file"])))
    folder = local(cooked, "geometry")
    folder.mkdir(exist_ok=True)
    records, used = {}, set()
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        for row in detail:
            if row["tier"] != 2:
                continue
            name, first = row["file"], row["first"]
            source = local(cooked, name)
            with source.open("rb") as stream:
                magic, actors, strokes, count = struct.unpack("<8sIII", stream.read(20))
            if magic != b"SCWORLD\x01" or actors or strokes or count + first > 256:
                raise ValueError(f"Invalid near tier: {name}")
            selected = slots.intersection(range(first, first + count))
            if not selected:
                continue
            fallback = []
            for slot in sorted(selected.intersection(proxies)):
                medium = proxies[slot]["row"]
                fallback.extend(["--proxy", str(slot), local(cooked, medium["file"]),
                                 str(slot - medium["first"])])
            policy = ["--bounded"] if bounded else ["--graph"] if graph else []
            subprocess.run(["cargo", "run", "--quiet", "--release", "--features", "levels,clusters",
                            "--example", "instance_geometry", "--", *policy,
                            *(["--page-codec"] if page_codec else []), *fallback, source, tmp, str(first),
                            *map(str, sorted(selected))], cwd=ROOT, check=True)
            parts = []
            for slot in range(first, first + count):
                if slot == first or ((slot in selected) != (slot - 1 in selected)):
                    parts.append(dict(first=slot, file=f"geometry/near_{slot}.scw", tier=2,
                                      residentOnly=slot in selected))
            records[name] = dict(source=digest(source), parts=parts)
            used.update(selected)
        if used != slots:
            raise ValueError(f"Missing near tiers for slots {sorted(slots - used)}. Repeat the cook stage.")
        files = {}
        for path in sorted(Path(tmp).iterdir()):
            files[path.name] = digest(path)
            path.replace(folder / path.name)
        manifest = dict(slots=sorted(slots), records=records, files=files, graph=graph)
        if bounded:
            manifest["bounded"] = True
        if page_codec:
            manifest["pageCodec"] = "planes"
        if proxies:
            manifest["proxies"] = list(proxies.values())
        index = Path(tmp) / "index.json"
        index.write_text(json.dumps(manifest, separators=(",", ":")), encoding="utf-8")
        index.replace(folder / "index.json")


def split(cooked, meta):
    """Substitute only the matching tier bundles. Keep original IDs and order."""
    plan = read(local(cooked, "geometry/index.json"))
    for proxy in plan.get("proxies", []):
        row = proxy["row"]
        if row not in meta["detail"] or digest(local(cooked, row["file"])) != proxy["digest"]:
            raise ValueError("The medium fallback changed. Repeat the geometry stage.")
    for name, expected in plan["files"].items():
        if digest(local(cooked, "geometry/" + name)) != expected:
            raise ValueError("Stale geometry bundle. Repeat the geometry stage.")
    parts = []
    remaining = plan["records"].copy()
    for row in meta["detail"]:
        record = remaining.pop(row["file"], None)
        if not record:
            parts.append(row)
        elif row["first"] != record["parts"][0]["first"] or digest(local(cooked, row["file"])) != record["source"]:
            raise ValueError("Near tier has changed. Repeat the geometry stage.")
        else:
            parts.extend(record["parts"])
    if remaining:
        raise ValueError("Missing near tier. Repeat the geometry stage.")
    meta["detail"] = parts
    if plan.get("graph"):
        # Spend part of the transfer savings on a finer cut in both profiles.
        meta["geometryError"] = 1
        if plan.get("proxies"):
            # Full spends more transfer on the distant cliff silhouettes.
            # Compact still uses twice geometryError, or two pixels.
            meta["fullGeometryError"] = 0.5
    return {i: local(cooked, f"geometry/{i}.scmesh") for i in plan["slots"]}


def pages(path):
    """The first GET covers header, directory and root. Emit each refinement separately."""
    data = path.read_bytes()
    magic, count, size = struct.unpack_from("<8sII", data)
    if magic != b"SCMESH\0\x01" or count < 1 or size != len(data):
        raise ValueError(f"Invalid mesh archive: {path}")
    end = 64 + count * 64
    for i in range(count):
        offset, length = struct.unpack_from("<II", data, 64 + i * 64 + 48)
        if end != offset or length == 0 or offset + length > size:
            raise ValueError(f"Invalid page range in {path}")
        end += length
        yield data[offset if i else 0:end]
    if end != size:
        raise ValueError(f"Invalid archive length: {path}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    cli.add_argument("--bounded", action="store_true", help="Use conservative graph and fallback errors")
    cli.add_argument("--graph", action="store_true", help="Partition by face adjacency and simplify paired seams")
    cli.add_argument("--page-codec", action="store_true", help="Repack pages for smaller lossless transfers")
    cli.add_argument("--sand", action="store_true", help="Stream Sand 01 and 04, implies --graph --page-codec")
    args = cli.parse_args()
    cook(args.work.resolve(), args.graph, args.page_codec, args.sand, args.bounded)
