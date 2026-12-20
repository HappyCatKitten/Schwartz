"""UE manifest, profile cooking, browser simulation and loss reporting."""

import json
import os
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE))

from tools.agent import chaos
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


class ProfileTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.scene = self.root / "scene.json"
        self.dest = self.root / "converted"
        textured_glb(self.root / "cube.glb")
        self.base = {"cls": "StaticMeshActor", "mesh": "cube", "label": "same"}
        self.box = {"simulate": False, "shape": "box", "half": [50, 50, 50]}
        self.ball = {
            "simulate": True,
            "shape": "sphere",
            "radius": 25,
            "mass_kg": 10,
            "restitution": 0.1,
            "friction": 0.8,
            "linear_damping": 0.1,
            "angular_damping": 0.3,
        }
        self.data = {
            "version": 1,
            "source": {"project": "UE", "map": "/Game/Lab", "units": "cm", "up": "Z"},
            "gravity_z": -950,
            "meshes": {"cube": {"name": "cube", "file": "cube.glb"}},
            "actors": [
                dict(
                    self.base, name="base", p=[0, 0, -50], s=[6, 6, 1], physics=self.box
                ),
                dict(self.base, name="moving", p=[0, 0, 300], physics=self.ball),
                dict(
                    self.base,
                    name="query",
                    p=[0, 0, 200],
                    physics={"collision": False},
                ),
            ],
            "constraints": [
                {
                    "name": "joint",
                    "a": None,
                    "b": "moving",
                    "kind": "weld",
                    "p": [0, 0, 300],
                    "break_force": 40,
                    "break_torque": 200,
                }
            ],
        }

    def convert(self):
        write(self.scene, self.data)
        report = convert_scene(self.scene, self.dest, size=8)
        return read(self.dest / NAME), report

    def test_capsule_and_limits_are_cooked_in_si_units(self):
        import math

        self.ball.update(shape="capsule", half_length=50)
        self.data["constraints"][0].update(
            kind="ball", frame_x=[1, 0, 0], frame_y=[0, 1, 0],
            angular_limits=[45, 0, 180],
        )
        doc, report = self.convert()
        self.assertEqual(report["stats"]["capsules"], 1)
        self.assertEqual(report["stats"]["angular_limits"], 1)
        _, _, scene = assemble(self.dest, doc, self.root)
        self.assertEqual(scene["chaos"]["bodies"][1][3:7], [3, 0.25, 0.5, 0.25])
        self.assertEqual(
            scene["chaos"]["limits"],
            [["joint", 1, 0, 0, 0, 0, 1, math.pi / 4, 0, math.pi]],
        )
        joint = doc["chaos"]["joints"][0]
        for edit in [
            dict(angular_limits=[-1, 2, 3]), dict(angular_limits=[0, 0, 181]),
            dict(frame_y=[-1, 0, 0]), dict(frame_x=[0, 0, 0]), dict(kind="weld"),
        ]:
            with self.subTest(edit=edit), self.assertRaises(ValueError):
                chaos.limit_row({**joint, **edit})

    def test_actor_mapping_units_and_break_thresholds(self):
        doc, report = self.convert()
        self.assertEqual(report["stats"]["disabled_colliders"], 1)
        self.assertNotIn("physics", doc["actors"][2])
        world, _, scene = assemble(self.dest, doc, self.root)
        self.assertEqual(world.settings[24], 9.5)
        self.assertTrue(all(a[19] == 0 for a in world.items))
        floor, ball = scene["chaos"]["bodies"]
        self.assertEqual(floor[4:7], [3, 0.5, 3])
        self.assertEqual(ball[0], "same-2")
        self.assertEqual(ball[3:7], [2, 0.25, 0.25, 0.25])
        self.assertEqual(ball[10:16], [10, 0.8, 0.1, 1, 0.1, 0.3])
        (joint,) = scene["chaos"]["joints"]
        self.assertEqual(joint[:7], ["joint", None, "same-2", 1, 0, 3, 0])
        self.assertAlmostEqual(joint[-3], 0.4 / 90)
        self.assertAlmostEqual(joint[-2], 0.02 / 90)
        doc["actors"][1]["scale"] = [5, 2, 4]
        self.assertEqual(
            chaos.body_values(doc["actors"][1], self.ball_in(doc))[1:4], [0.5] * 3
        )

    @staticmethod
    def ball_in(doc):
        return doc["actors"][1]["physics"]

    def test_mirror_offset_scale_and_spin(self):
        raw = dict(
            self.box,
            simulate=True,
            center=[10, 20, -40],
            half=[10, 50, 90],
            mass_kg=4,
            velocity=[100, 200, 300],
            angular_velocity=[1, 2, 3],
        )
        body = chaos.import_body(raw, "box", [], Counter())
        actor = {"asset": "cube", "scale": [2, 5, 4], "mirror_x": True}
        packet = chaos.body_values(actor, body)
        self.assertEqual(packet[1:7], [0.2, 4.5, 2, -0.2, -2, 0.8])
        self.assertEqual(packet[-6:], [1, 3, 2, -1, -3, -2])

    def test_skip_invalid_body_and_dangling_joint(self):
        self.ball["mass_kg"] = -1
        doc, report = self.convert()
        self.assertNotIn("physics", doc["actors"][1])
        self.assertEqual(doc["chaos"]["joints"], [])
        self.assertEqual(report["stats"]["skipped"], 2)
        self.assertTrue(
            any("no imported collision body" in s for s in report["warnings"])
        )

    def test_reject_ambiguous_constraint(self):
        self.data["actors"].append(dict(self.data["actors"][1]))
        doc, report = self.convert()
        self.assertFalse(doc["chaos"]["joints"])
        self.assertEqual(report["skipped"]["Invalid or unresolved joint"], 1)

    def test_static_back_compatibility_and_disabled_colliders(self):
        for row in self.data["actors"][:2]:
            del row["physics"]
        del self.data["constraints"]
        doc, report = self.convert()
        _, _, scene = assemble(self.dest, doc, self.root)
        self.assertNotIn("chaos", doc)
        self.assertNotIn("chaos", scene)
        self.assertNotIn("dynamic_bodies", report["stats"])

    def test_validate_edited_project(self):
        doc, _ = self.convert()
        self.ball_in(doc)["gravity"] = "false"
        with self.assertRaisesRegex(ValueError, "gravity"):
            assemble(self.dest, doc, self.root)
        self.ball_in(doc)["gravity"] = True
        doc["chaos"]["joints"][0]["b"] = "missing"
        with self.assertRaisesRegex(ValueError, "Unresolved"):
            assemble(self.dest, doc, self.root)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_compiled_browser_plays_and_reports_breakage(self):
        self.convert()
        page = build(self.dest, agent=True)["html"]
        steps = [
            {
                "frames": 12,
                "expect": {
                    "body.same-2.y": {"min": 2.7, "max": 2.9},
                    "joint.joint.broken": True,
                },
            },
            {
                "frames": 90,
                "expect": {
                    "body.same-2.y": {"min": 0.2, "max": 0.3},
                    "peakContacts": {"min": 1},
                },
            },
            {
                "frames": 7,
                "impulse": ["same-2", 0, 50, 0],
                "expect": {"body.same-2.y": {"min": 0.6}},
            },
        ]
        result = run_browser(
            {
                "mode": "playtest",
                "html": page,
                "steps": steps,
                "output": str(self.root),
                "width": 240,
                "height": 136,
            },
            self.root,
        )
        self.assertTrue(result["passed"], json.dumps(result["steps"])[:2000])
        self.assertEqual(result["assertions"], 5)


if __name__ == "__main__":
    unittest.main()
