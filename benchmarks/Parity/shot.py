"""CPU-only verification of the offline lighting conversion, including SCWORLD readback."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import struct
import sys
import tempfile

import numpy as np
from scipy.spatial.transform import Rotation

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.agent import unreal_shot
from tools.agent.lighting import _lamp_light
from tools.agent.scene import assemble
from tools.agent.unreal import unique


def cook(actors, lighting, audit):
    card = dict(name="grey", asset="box", scale=[1, 0.02, 1], at=[0, -0.01, 0],
                color=[0.18] * 3, roughness=1, metallic=0)
    doc = dict(title="Shot check", terrain="void", actors=[card, *actors], assets={}, materials={},
               unreal={"shot": audit}, lighting=lighting)
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        world, pack, _ = assemble(folder, doc, folder)
        stage = folder / "test.scw"
        world.write(stage)
        raw = stage.read_bytes()
    magic, count, _, _ = struct.unpack_from("<8s3I", raw)
    if magic != b"SCWORLD\x01" or count != 1 + len(actors):
        raise ValueError("Unexpected binary scene layout")
    settings = np.frombuffer(raw, "<f4", count=40, offset=20)
    rows = np.frombuffer(raw, "<f4", count=count * 32, offset=204).reshape(count, 32)
    return rows, settings, pack


def calibration():
    """Unoccluded neutral receiver at normal incidence. Validate the actual static-light evaluator."""
    # A 2 m high downward rectangle, 10 m range, +1 EV. The built-in bake uses a
    # centre sample, smoothed inverse-square attenuation and a quartic range window.
    distance, radius, ev = 2, 10, 1
    lumens = math.pi**2 * (distance**2 + 0.18) / (1 - (distance / radius)**4)**2 / 2**ev
    light = dict(path="/Fixture/Rect", cls="RectLight", visible=True, actor="fixture", p=[0, 0, 200],
                 q=[0, math.sqrt(0.5), 0, math.sqrt(0.5)],
                 settings=dict(source_width=40, source_height=20, intensity=lumens, intensity_units="LUMENS",
                               light_color=[255] * 4, cast_shadows=False, attenuation_radius=1000))
    volume = dict(path="/Fixture/Grade", cls="PostProcessVolume", visible=True,
                  settings=dict(unbound=True, priority=0, blend_weight=1),
                  overrides=dict(auto_exposure_bias=ev))
    settings, actors, audit = unreal_shot.convert(dict(version=1, source={}, components=[volume, light]))
    rows, cfg, _ = cook([dict(actors[0][1], name="fixture")], settings, audit)
    if int(rows[1, 2]) != 516 or cfg[4] != 0 or cfg[6] != 0 or cfg[7] != 0:
        raise ValueError("Calibration rig must use one unshadowed rectangular light and no ambient, sun or fog")
    flux = _lamp_light(None, rows[1:], np.zeros((1, 3)), np.array([[0, 1, 0]], dtype=float))[0]
    observed = rows[0, 12:15] * flux * (2 ** float(cfg[12]))
    np.testing.assert_allclose(observed, 0.18, rtol=0, atol=1e-6)
    return dict(method="Static bake, direct Lambertian, linear RGB before tone mapping",
                lumens=lumens, exposureEV=float(cfg[12]), expected=0.18, observed=observed.tolist(),
                maxAbsoluteError=float(np.max(abs(observed - 0.18))))


def inspect(data):
    """Check all declared components, active overrides and actual local light records."""
    doc = dict(actors=[], unreal={}, lighting={})
    unreal_shot.attach(data, doc, [], None, [], Counter(), Counter(), {"grey"}, unique)
    audit = doc["unreal"]["shot"]
    raw = data["shot"]["components"]
    mapped = audit["components"]
    if {r["path"] for r in raw} != {r["path"] for r in mapped} or len(mapped) != len(raw):
        raise ValueError("Shot audit lost source components")
    overrides, translated = 0, 0
    for row in mapped:
        keys = set(row.get("overrides", {}))
        overrides += len(keys)
        translated += len(keys & row["mapped"].keys())
        if keys - row["mapped"].keys() - row["exceptions"].keys():
            raise ValueError(f"Unaccounted override on {row['path']}")
        if (row.get("error") or row.get("warnings") or not (row["mapped"] or row["exceptions"])):
            raise ValueError(f"Incomplete source record for {row['path']}")
    if "ocean" not in data:
        rows, _, _ = cook(doc["actors"], doc["lighting"], audit)
        records = {a["name"]: r for a, r in zip(doc["actors"], rows[1:])}
        for source in mapped:
            if "target" not in source:
                continue
            row = records[source["target"]]
            cfg = source["settings"]
            np.testing.assert_allclose(row[3:6], np.array(source["p"])[[0, 2, 1]] / 100, atol=1e-5)
            axes = Rotation.from_quat(source["q"]).as_matrix()[[0, 2, 1]][:, [1, 2, 0]] * [1, 1, -1]
            basis = Rotation.from_euler("YXZ", row[[7, 6, 8]], degrees=True).as_matrix()
            np.testing.assert_allclose(basis, axes, atol=1e-5)
            flags = {"RectLight": 512, "PointLight": 0, "SpotLight": 256}[source["cls"]]
            if int(row[2]) != flags + (0 if cfg["cast_shadows"] else 4):
                raise ValueError("Incorrect light or shadow flags")
            if flags == 512:
                np.testing.assert_allclose(row[9:11], np.clip([cfg["source_width"] / 100,
                                                             cfg["source_height"] / 100], 0.005, 1000))
            if flags == 256:
                np.testing.assert_allclose(row[9], np.clip(cfg["outer_cone_angle"], 1, 89))
            np.testing.assert_allclose(row[27], np.clip(cfg["attenuation_radius"] / 100, 0.05, 500))
            rgb = np.asarray(cfg["light_color"][:3]) / 255
            linear = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055)**2.4)
            np.testing.assert_allclose(row[12:15]**2 * row[17], linear * source["candela"] * audit["lightGain"],
                                       rtol=1e-6, atol=1e-9)
    return dict(source=audit["source"], components=len(mapped), counts=audit["counts"], overrides=overrides,
                mappedOverrides=translated, namedOverrideExceptions=overrides - translated,
                localLights=len(doc["actors"]), lighting=doc["lighting"], notes=audit["notes"],
                scope="Source and SCWORLD fixture checks. No geometry, GPU or final-image comparison.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scene", type=Path, help="Optional Unreal export scene.json")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    result = {"greyCard": calibration()}
    if args.scene:
        result["shot"] = inspect(json.loads(args.scene.read_text()))
    report = json.dumps(result, indent=2, allow_nan=False)
    if args.out:
        args.out.write_text(report + "\n")
    else:
        print(report)


if __name__ == "__main__":
    main()
