"""Cross-check editable material reimport, state links and offline swatch previews."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.agent.project import read, write, inside
from tools.agent.unreal import unreal


def require(value, message):
    if not value:
        raise ValueError(message)


def digest(value):
    data = json.dumps(value, sort_keys=True, allow_nan=False, separators=(",", ":"))
    return hashlib.sha256(data.encode()).hexdigest()


def inspect_review(root):
    audit = read(root / "conversion/report.json")["materialReview"]
    previews = {}
    counts = Counter()
    for row in audit["records"]:
        key = (row["domain"], row["source"])
        require(all(key) and row["reason"] and row["property"], "Unattributed result")
        preview = inside(root, "conversion", row["thumbnail"])
        with Image.open(preview) as image:
            image.load()
            require(image.format == "WEBP" and min(image.size) >= 64, "Invalid thumbnail")
        h = hashlib.sha256(preview.read_bytes()).hexdigest()
        require(h == previews.setdefault(key, h), "Conflicting images for a surface")
        counts[row["status"]] += 1
    require(counts == audit["counts"], "Mismatched decision totals")
    require(len(previews) == audit["sourceCount"], "Missing material preview")
    require(not counts["unverified"], "Unresolved origin")
    return dict(previews=len(previews), decisions=dict(counts),
                approximations=audit["reviewCount"],
                thumbnails=digest(sorted((*key, h) for key, h in previews.items())))


def verify(first, second, path, size):
    previous, clean, edited = (path / n for n in ("prior", "current", "preserved"))
    path.mkdir(parents=True, exist_ok=False)
    def import_project(src, out, preserve=None):
        opts = argparse.Namespace(sub="convert", source=str(src), out=out.name, size=size,
                                  map=None, camera=None, build=False, preview=False,
                                  preserve_materials=preserve.name if preserve else None)
        unreal(path, opts)

    import_project(first, previous)
    import_project(second, clean)
    original = read(previous / "schwartz.json")
    fresh = read(clean / "schwartz.json")
    state = original["unreal"]["materialImport"]
    changed = next(a for a in original["actors"] if a["name"] in state["actors"])
    edit = dict(roughness=0.22, color=[0.7, 0.1, 0.4])
    require(all(changed.get(k) != v for k, v in edit.items()), "Probe already set")
    changed.update(edit)
    write(previous / "schwartz.json", original)
    previous_digest = digest(original)
    import_project(second, edited, previous)
    require(previous_digest == digest(read(previous / "schwartz.json")), "Previous project modified")
    final = read(edited / "schwartz.json")
    report = read(edited / "conversion/report.json")["materialReimport"]
    require(report["counts"] == {"preserved": 1}, "Unexpected edit count")
    one, = report["entries"]
    require(set(one["fields"]) == set(edit), "Missing changed fields")
    target, = [a for a in fresh["actors"] if a["name"] == one["target"]]
    require(all(target.get(k) != v for k, v in edit.items()), "Test edit hidden by source")
    target.update(edit)
    require(final["actors"] == fresh["actors"], "Unrelated actors or transforms changed")
    links = final["unreal"]["materialImport"]
    slots = [slot for mesh in links["assets"].values() for slot in mesh["slots"]]
    require(slots and not any(s["uncertain"] for s in slots), "Ambiguous material slot")
    mapped = inspect_review(edited)
    require(mapped == inspect_review(clean), "Tint override changed source evidence")
    raw = read(second)
    decisions = Counter()
    for section in ("materialSources", "decalMaterialSources"):
        for record in raw.get(section, {}).values():
            decisions.update(prop["status"] for prop in record["properties"].values())
    return dict(map=raw["source"]["map"], actorLinks=len(links["actors"]),
                slots=len(slots), ambiguous=0, propertyStatus=dict(decisions),
                verifiedReview=mapped, actor=target["name"], edits=edit,
                otherActorFieldsChanged=False, previousProjectJSONChanged=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path, help="Older editor scene.json")
    parser.add_argument("second", type=Path, help="Newer editor scene.json")
    parser.add_argument("trial", type=Path, help="Fresh working directory")
    parser.add_argument("--size", type=int, default=128)
    args = parser.parse_args()
    require(args.size in (16, 32, 64, 128, 256, 512, 1024), "Expected a power of two, 16–1024 pixels")
    path = args.trial.resolve()
    first, second = (f.resolve(strict=True) for f in (args.first, args.second))
    require(all(not path.is_relative_to(f.parent) for f in (first, second)), "Separate the trial from inputs")
    result = verify(first, second, path, args.size)
    result["textureSize"] = args.size
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
