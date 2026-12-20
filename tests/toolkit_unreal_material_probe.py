"""Read an existing scene's material graphs in a UE -nullrhi commandlet.

Set SCHWARTZ_MATERIAL_INPUT to the original scene.json and
SCHWARTZ_MATERIAL_PROBE to a fresh folder outside the project. This probe
checks property translation and references without re-exporting every image.
"""
import json
import os
from pathlib import Path
import runpy


def probe():
    import unreal as u

    src = Path(os.environ["SCHWARTZ_MATERIAL_INPUT"])
    dest = Path(os.environ["SCHWARTZ_MATERIAL_PROBE"])
    stage = dest / "glb"
    (stage / "textures").mkdir(parents=True)
    data = json.loads(src.read_bytes())
    script = Path(__file__).resolve().parents[1] / "tools/agent/unreal_export.py"
    exporter = runpy.run_path(str(script))
    asset, get = exporter["asset"], exporter["get"]

    class Probe(exporter["Materials"]):
        def grayscale(self, texture):
            super().image(texture, False)
            return super().grayscale(texture)

        def image(self, texture, normal):
            if not isinstance(texture, u.Texture2D):
                raise ValueError("Expected Texture2D")
            flip = normal and not get(texture, "flip_green_channel", False)
            key = asset(texture) + ("#normal" if flip else "")
            uri = "textures/" + exporter["filename"](texture, key) + ".png"
            self.sources[uri] = dict(asset=asset(texture))
            return uri

    warnings, changed, errors = set(), [], {}
    reader = Probe(stage, warnings)
    for group, fn in (("materials", reader.convert), ("decalMaterials", reader.decal)):
        for path, expected in data.get(group, {}).items():
            try:
                obj = u.load_asset(path)
                if not obj:
                    raise ValueError("Asset unavailable")
                actual = fn(obj)
                if group == "decalMaterials":
                    actual = reader.decals[actual]
                if actual != expected:
                    changed.append(path)
            except Exception as exc:
                errors[path] = str(exc)
    result = dict(materialSources=reader.records, decalMaterialSources=reader.decal_records,
                  materials=reader.cache, decalMaterials=reader.decals,
                  warnings=sorted(warnings), changed=changed, errors=errors,
                  source=data["source"]["map"], engine=u.SystemLibrary.get_engine_version())
    (dest / "probe.json").write_text(json.dumps(result, indent=2, allow_nan=False))
    print("MATERIAL_PROBE", len(reader.cache), "materials", len(reader.decals), "decals",
          len(changed), "changes", len(errors), "errors", len(warnings), "warnings")
    if errors:
        raise RuntimeError("Could not read all requested materials")


if __name__ == "__main__":
    probe()
