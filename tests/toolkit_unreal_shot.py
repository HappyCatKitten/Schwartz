"""CPU-only shot import checks. No editor or GPU required."""

import argparse
import json
import math
from pathlib import Path
import runpy
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import numpy as np
from scipy.spatial.transform import Rotation

from benchmarks.Parity.shot import calibration, inspect
from tools.agent import packager, unreal_shot as rig, unreal_shot_export
from tools.agent.lighting import _lamp_light
from tools.agent.project import read, write
from tools.agent.scene import assemble
from tools.agent.unreal import unreal

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


def record(cls, name, **settings):
    return dict(cls=cls, actor=name, label=name, component="root", path=f"/Game/Map.{name}.root",
                p=[125, -235, 640], q=Rotation.from_euler("ZYX", [30, 65, 87], degrees=True).as_quat().tolist(),
                visible=True, settings=settings)


def light(cls="RectLight", name="Key", **settings):
    cfg = dict(intensity=4, intensity_units="<LightUnits.CANDELAS: 1>", light_color=[1, 128, 255, 255],
               cast_shadows=False, attenuation_radius=600, source_width=80, source_height=40,
               outer_cone_angle=55, inner_cone_angle=42)
    cfg.update(settings)
    return record(cls, name, **cfg)


def grade(name="Grade", **overrides):
    row = record("PostProcessVolume", name, priority=1, unbound=True, blend_weight=1)
    row["overrides"] = overrides
    return row


def shot(*records):
    return dict(version=1, source=dict(map="/Game/Map", project="Test.uproject"), components=list(records))


class Conversion(unittest.TestCase):
    def test_photometry(self):
        for shape, solid_angle in (("PointLight", 4 * math.pi), ("SpotLight", math.pi), ("RectLight", math.pi)):
            cd = rig.candela(shape, dict(intensity=80, intensity_units="LUMENS", outer_cone_angle=60))
            self.assertAlmostEqual(cd, 80 / solid_angle)
        self.assertAlmostEqual(rig.candela("RectLight", dict(intensity_units="NITS", intensity=20,
                                                             source_width=200, source_height=50)), 20)
        self.assertAlmostEqual(rig.candela("PointLight", dict(intensity_units="NITS", intensity=20,
                                                              source_radius=50, source_length=100)), 40 * math.pi)
        self.assertAlmostEqual(rig.candela("SpotLight", dict(intensity_units="UNITLESS", intensity=625)), 1)
        self.assertAlmostEqual(rig.linear_rgb([0, 1, 0])[1], 1 / 255 / 12.92)

    def test_card(self):
        self.assertLess(calibration()["maxAbsoluteError"], 1e-6)

    def test_cooked_lights(self):
        rows = [light(), light("SpotLight", "Spot", cast_shadows=True), light("PointLight", "Fill")]
        data = dict(source=dict(map="/Game/Map"), actors=[], shot=shot(*rows))
        self.assertEqual(inspect(data)["localLights"], 3)
        data["actors"].append(dict(name="Missing", cls="SkyLight"))
        with self.assertRaisesRegex(ValueError, "Unaccounted"):
            inspect(data)

    def test_environment(self):
        sun = light("DirectionalLight", "Sun", intensity=200)
        sky = light("SkyLight", "Sky", intensity=2)
        fog = record("ExponentialHeightFog", "Fog", fog_density=0.1, fog_height_falloff=0.5)
        cfg, lamps, audit = rig.convert(shot(fog, light(), sky, sun))
        self.assertAlmostEqual(cfg["power"], 100)
        self.assertAlmostEqual(cfg["ambient"], 1)
        self.assertAlmostEqual(cfg["exposure"], 1)
        self.assertAlmostEqual(lamps[0][1]["glow"], 2)
        self.assertEqual(audit["lightGain"], 0.5)
        self.assertFalse(cfg["sunShadows"])
        self.assertAlmostEqual(cfg["skyTint"][1], 0.2158605001)
        self.assertEqual(cfg["skyTint"], cfg["sunTint"])
        self.assertAlmostEqual(cfg["fog"], 0.01 * math.log(2)**2 * 2**0.32)
        self.assertAlmostEqual(cfg["fogHeight"], 20 / math.log(2))
        az, el = map(math.radians, [cfg["azimuth"], cfg["elevation"]])
        direction = [math.cos(el) * math.sin(az), math.sin(el), -math.cos(el) * math.cos(az)]
        np.testing.assert_allclose(direction, -Rotation.from_quat(sun["q"]).as_matrix()[[0, 2, 1], 0])
        self.assertIn("cast_shadows", audit["components"][-1]["exceptions"])
        weather, _, exceptions = rig.convert(shot(sun, sky, fog), weather=True)
        self.assertEqual(weather, {})
        for r in exceptions["components"]:
            self.assertIn("weather", r["exceptions"]["component"])

    def test_volumes(self):
        a = grade("Low", auto_exposure_bias=1, color_contrast=[1.15] * 3 + [1], motion_blur_amount=0.5)
        b = grade("High", auto_exposure_bias=-2, color_saturation=[1, 0.5, 1, 1], bloom_intensity=0.4)
        b["settings"]["priority"] = 2
        camera = dict(record("CameraPostProcess", "Lens", post_process_blend_weight=1),
                      overrides=dict(auto_exposure_bias=3))
        bounded = grade("Bound", vignette_intensity=0.4)
        bounded["settings"]["unbound"] = False
        inactive = dict(grade("Off", vignette_intensity=0.9), visible=False)
        partial = grade("Partial", vignette_intensity=0.7)
        partial["settings"]["blend_weight"] = 0.5
        rig_data = shot(a, b, camera, bounded, inactive, partial)
        cfg, _, audit = rig.convert(rig_data, "Lens")
        self.assertEqual(cfg["exposure"], 3)
        self.assertEqual(cfg["bloom"], 0.4)
        self.assertEqual(cfg["contrast"], 1.15)
        self.assertEqual(cfg["saturation"], 1)
        self.assertEqual(cfg["vignette"], 0)
        self.assertEqual(audit["counts"]["disabled"], 1)
        for row in audit["components"]:
            self.assertFalse(set(row["overrides"]) - row["mapped"].keys() - row["exceptions"].keys())
        reversed_data = dict(rig_data, components=rig_data["components"][::-1])
        self.assertEqual(audit, rig.convert(reversed_data, "Lens")[2])
        self.assertEqual(rig.convert(rig_data, "Other")[0]["exposure"], -2)

    def test_losses(self):
        rows = [light(name=str(i), intensity=i) for i in range(33)]
        rows += [light(name="ev", intensity_units="EV"), light(name="ies", use_ies_brightness=True),
                 light(name="falloff", use_inverse_squared_falloff=False),
                 dict(light(name="hidden"), visible=False), dict(light(name="bad"), q=[0] * 4)]
        _, actors, audit = rig.convert(shot(*rows))
        self.assertEqual(len(actors), 32)
        self.assertEqual(len(audit["components"]), len(rows))
        self.assertEqual(audit["counts"]["unsupported"], 5)
        self.assertEqual(audit["counts"]["disabled"], 1)
        for row in audit["components"]:
            if not row["mapped"]:
                self.assertIn("component", row["exceptions"])
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            rig.convert(shot(light(), light()))

    def test_offline_conversion(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "export" / "scene.json"
            source.parent.mkdir()
            textured_glb(source.parent / "frame.glb")
            panel = light()
            obj = dict(name="Wall", cls="StaticMeshActor", p=[0, 0, 0], mesh="/Game/Frame")
            data = dict(version=1, source=dict(project="Test.uproject", map="/Game/Map", units="cm", up="Z"),
                        actors=[obj, dict(panel, name="Key")], meshes={"/Game/Frame": dict(name="frame", file="frame.glb")},
                        shot=shot(panel, grade(auto_exposure_bias=1, color_saturation=[0.6, 0.6, 0.6, 1]),
                                  light("DirectionalLight", "Sun")))
            write(source, data)
            opts = argparse.Namespace(sub="convert", source="export/scene.json", out="Port", build=False,
                                      preview=False, size=8, camera=None, map=None)
            result = unreal(root, opts, root)
            port = root / "Port"
            doc, audit = read(port / "schwartz.json"), read(port / "conversion/report.json")["shot"]
            self.assertEqual(result["stats"]["lights"], 2)
            self.assertEqual(doc["unreal"]["shot"], audit)
            self.assertEqual(len(doc["actors"]), 2)
            actor = doc["actors"][-1]
            self.assertEqual(actor["name"], "Key")
            self.assertEqual(actor["scale"], [0.8, 0.4, 1])
            self.assertEqual(actor["glow"], 4)
            self.assertEqual(actor["range"], 6)
            actor["scale"][0] = 2
            world, pack, scene = assemble(port, doc, root)
            self.assertEqual(world.settings[12], 1)
            self.assertEqual(world.settings[14], 0.6)
            self.assertEqual(world.settings[29], 0)
            self.assertEqual(world.items[-1][2], 516)
            self.assertEqual(world.items[-1][9], 2)
            self.assertTrue(pack["lightShapes"]["rect"])
            self.assertEqual(pack["shot"]["illumination"]["sun"], doc["lighting"]["sunTint"])
            self.assertNotIn("/Game/Map", json.dumps([pack, scene]))
            write(root / "scene.json", scene)
            write(root / "pack.json", pack)
            (root / "sdk.mjs").write_text("// SDK stub. This test exercises the packager, not a browser.")
            write(root / "build.json", dict(modules=[], wasm_bytes=0, embedded_wasm_bytes=0, host_js_bytes=0))
            with patch.object(packager.subprocess, "run", return_value=SimpleNamespace(returncode=0)) as build:
                packager.compile_game(root, root / "index.html", root, False)
                command = build.call_args.args[0]
                self.assertIn("rect_lights", command[command.index("--modules") + 1])
                page = (root / "index.html").read_text()
                self.assertIn("engine.setIllumination(pack.shot.illumination)", page)
                self.assertNotIn("/Game/Map", page)
            actor["light"]["castShadows"] = 1
            with self.assertRaisesRegex(ValueError, "shadow"):
                assemble(port, doc, root)

    def test_bake_shadow_flag(self):
        lamp = np.zeros(32)
        lamp[3:6], lamp[12:15], lamp[17], lamp[27] = [0, 1, 0], 1, 10, 5
        blocker = SimpleNamespace(run=lambda *args, **kwargs: np.zeros(1))
        p, n = np.zeros((1, 3)), np.array([[0, 1, 0]])
        self.assertEqual(_lamp_light(blocker, [lamp], p, n).max(), 0)
        lamp[2] = 4
        self.assertGreater(_lamp_light(blocker, [lamp], p, n).min(), 0)


class Collector(unittest.TestCase):
    def test_runpy_blueprint_and_overrides(self):
        class Object:
            def __init__(self, path, *children, **kwargs):
                self.path, self.children = path, children
                self.__dict__.update(kwargs)

            def get_name(self):
                return self.path.split(".")[-1]

            def get_actor_label(self):
                return self.get_name()

            def get_path_name(self):
                return self.path

            def get_components_by_class(self, cls):
                return self.children

            def get_class(self):
                return Object(type(self).__name__)

            def get_world_transform(self):
                xyz = SimpleNamespace(x=1, y=2, z=3)
                return SimpleNamespace(rotation=SimpleNamespace(x=0, y=0, z=0, w=1),
                                       translation=xyz, scale3d=xyz)

            get_actor_transform = get_world_transform

        class Point(Object):
            pass

        class Spot(Point):
            pass

        class Volume(Object):
            pass

        class Broken(Point):
            def get_world_transform(self):
                raise ValueError("unavailable")

        spot = Spot("/Game/Map.BP.Main", **light("SpotLight")["settings"])
        spot.ies_texture = Object("/Game/Fixture.IES")
        actor = Object("/Game/Map.BP", spot, Point("/Game/Map.BP.Off", hidden_in_game=True),
                       Point("/Game/Map.BP.Helper", is_editor_only=True), Broken("/Game/Map.BP.Broken"))
        pp = SimpleNamespace(
            override_bloom_intensity=True, bloom_intensity=0.25, override_vignette_intensity=False,
            vignette_intensity=0.5, export_text=lambda: "(bOverride_UnknownNewEffect=True)",
            weighted_blendables=SimpleNamespace(array=[SimpleNamespace(weight=1, object=Object("/Game/Effect.M"))]),
        )
        volume = Volume("/Game/Map.Post", enabled=True, settings=pp, unbound=True, priority=0, blend_weight=1)
        source = dict(project="Test.uproject", map="/Game/Map", engine="test")
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "Map.umap").write_bytes(b"fixture")
            paths = SimpleNamespace(convert_relative_path_to_full=str, project_content_dir=lambda: tmp)
            api = SimpleNamespace(PostProcessVolume=Volume, SceneComponent=Object, Paths=paths,
                                  PointLightComponent=Point, SpotLightComponent=Spot)
            collect = runpy.run_path(unreal_shot_export.__file__)["collect"]
            doc = collect([volume, actor], source, api)
            self.assertEqual(doc, collect([actor, volume], source, api))
            self.assertNotIn(tmp, json.dumps(doc, allow_nan=False))
            self.assertEqual(len(doc["source"]["mapSha256"]), 64)
        self.assertEqual(len(doc["components"]), 4)
        cfg, lamps, audit = rig.convert(doc)
        self.assertEqual(cfg["bloom"], 0.25)
        self.assertEqual(len(lamps), 1)
        self.assertEqual(lamps[0][1]["light"]["shape"], "spot")
        self.assertEqual(set(audit["assets"]), {"/Game/Effect.M", "/Game/Fixture.IES"})
        entries = {row["path"].split(".")[-1]: row for row in audit["components"]}
        self.assertEqual(entries["Off"]["status"], "disabled")
        self.assertIn("Could not read", entries["Broken"]["error"])
        self.assertIn("UnknownNewEffect", entries["Post"]["exceptions"])
        self.assertNotIn("vignette_intensity", entries["Post"]["overrides"])

    def test_preview_fallback_is_named(self):
        cfg, actors, audit = rig.convert(shot())
        self.assertNotIn("power", cfg)
        self.assertNotIn("ambient", cfg)
        self.assertFalse(actors)
        self.assertIn("No authored lights", audit["notes"][0])


if __name__ == "__main__":
    unittest.main()
