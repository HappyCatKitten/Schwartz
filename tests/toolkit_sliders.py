"""Prismatic UE constraints, cooked packets and optional WebAssembly simulation."""

import math
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as Record

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import chaos
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene
from tools.agent.unreal_chaos_export import constraint
from tools.agent.unreal_fracture import box, glb

if __package__:
    from .toolkit_chaos_export import Joint, body, vector
else:
    from toolkit_chaos_export import Joint, body, vector


class Sliders(unittest.TestCase):
    def setUp(self):
        self.joint = Joint(body("part"))
        self.joint.profile.twist_limit.twist_motion = "ACM_LOCKED"
        self.linear = self.joint.profile.linear_limit
        self.linear.z_motion = "LCM_LIMITED"
        self.linear.limit = 60
        self.joint.get_world_transform = lambda: Record(scale3d=vector(-1.2, 1.5, 2))
        self.warnings = set()

    def export(self):
        return constraint(self.joint, "Rail", {"part": ["Cart"]}, self.warnings)

    def test_scale_and_axes(self):
        self.assertAlmostEqual(self.export()["travel"], 72)
        self.joint.constraint_instance.scale_linear_limits = False
        self.assertEqual(self.export()["travel"], 60)
        self.linear.z_motion = "locked"
        for axis, expected in zip(
            "xyz", ([0, 1, 0], [-1, 0, 0], [0, 0, 1]), strict=True
        ):
            setattr(self.linear, axis + "_motion", "free")
            raw = self.export()
            self.assertEqual(raw["kind"], "slider")
            self.assertEqual(raw["axis"], expected)
            self.assertNotIn("travel", raw)
            setattr(self.linear, axis + "_motion", "locked")
        self.assertFalse(self.warnings)

    def test_tiny_limit_and_unsupported_options(self):
        self.linear.limit = 0.01
        self.assertEqual(self.export()["kind"], "weld")
        self.linear.limit = 10
        self.linear.soft_constraint = True
        self.linear.stiffness = 200
        self.linear.damping = 2
        self.joint.profile.linear_drive = Record(
            z_drive=Record(enable_velocity_drive=True)
        )
        self.assertEqual(self.export()["kind"], "slider")
        self.assertIn("soft slider", str(self.warnings))
        self.assertIn("linear drive", str(self.warnings))
        self.linear.stiffness = self.linear.damping = 0
        self.assertNotIn("travel", self.export())
        self.linear.x_motion = "free"
        with self.assertRaisesRegex(ValueError, "one sliding axis"):
            self.export()
        self.linear.x_motion = "locked"
        self.joint.profile.twist_limit.twist_motion = "free"
        with self.assertRaisesRegex(ValueError, "locked rotation"):
            self.export()

    def test_edited_joint_validation(self):
        raw = self.export()
        bodies = {"Cart": {"mass": 1}}
        joint = chaos.import_joint(raw, {"Cart": "Cart"}, bodies)
        for change in (
            {"travel": 0},
            {"travel": math.nan},
            {"travel": -1},
            {"axis": [0, 0, 0]},
            {"kind": "weld"},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                chaos.joint_row({**joint, **change}, bodies)

    def convert(self, root):
        vertices, faces = box([-25] * 3, [25] * 3)
        (root / "cube.glb").write_bytes(glb({"vertices": vertices, "faces": faces})[0])
        base = {"cls": "StaticMeshActor", "mesh": "cube"}
        physics = {"shape": "box", "half": [25] * 3, "mass_kg": 1, "simulate": True}
        vertical = self.export()
        vertical.update(a=None, b="Cart", p=[0, 0, 200])
        vertical.pop("break_torque")
        self.linear.z_motion = "locked"
        self.linear.x_motion = "free"
        horizontal = self.export()
        horizontal.update(name="Guide", a="Runner", b=None, p=[300, 0, 200])
        horizontal.pop("break_torque")
        write(
            root / "scene.json",
            {
                "version": 1,
                "source": {
                    "project": "Slider",
                    "map": "/Game/Lift",
                    "units": "cm",
                    "up": "Z",
                },
                "meshes": {"cube": {"name": "cube", "file": "cube.glb"}},
                "actors": [
                    {**base, "name": "Cart", "p": [0, 0, 200], "physics": physics},
                    {
                        **base,
                        "name": "Runner",
                        "p": [300, 0, 200],
                        "physics": {**physics, "velocity": [0, 200, 0]},
                    },
                ],
                "constraints": [vertical, horizontal],
            },
        )
        dest = root / "converted"
        result = convert_scene(root / "scene.json", dest, size=8)
        self.assertEqual(result["stats"]["sliders"], 2)
        self.assertEqual(result["stats"]["joints"], 2)
        return dest

    def test_world_anchors_and_si_units(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = self.convert(root)
            doc = read(dest / NAME)
            _, _, scene = assemble(dest, doc, root)
            self.assertEqual(scene["chaos"]["joints"], [])
            finite, free = scene["chaos"]["sliders"]
            self.assertEqual(
                finite, ["Rail", None, "Cart", 4, 0, 2, 0, 0, 1, 0, 0, 0, 0, 0.72]
            )
            self.assertEqual(
                free, ["Guide", "Runner", None, 4, 3, 2, 0, 0, 0, 1, 0, 0, 0, -1]
            )

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_browser_slider_only_profile(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = self.convert(root)
            steps = [
                {
                    "frames": 90,
                    "expect": {
                        "body.Cart.y": {"min": 1.279, "max": 1.281},
                        "body.Cart.speed": {"max": 0.001},
                        "body.Runner.z": {"min": 2.9, "max": 3.1},
                        "body.Runner.y": {"min": 1.99, "max": 2.01},
                    },
                },
                {
                    "frames": 13,
                    "impulse": ["Cart", 2, 9, -1],
                    "expect": {
                        "body.Cart.y": {"min": 2.7, "max": 2.73},
                        "body.Cart.x": {"min": -0.01, "max": 0.01},
                        "body.Cart.z": {"min": -0.01, "max": 0.01},
                    },
                },
                {
                    "frames": 90,
                    "expect": {
                        "body.Cart.y": {"min": 1.279, "max": 1.281},
                        "joint.Rail.broken": False,
                        "joint.Guide.broken": False,
                    },
                },
            ]
            result = run_browser(
                {
                    "mode": "playtest",
                    "html": build(dest, agent=True)["html"],
                    "output": str(root),
                    "width": 240,
                    "height": 136,
                    "steps": steps,
                },
                root,
            )
            self.assertTrue(
                result["passed"], str([s["failed"] for s in result["steps"]])
            )


if __name__ == "__main__":
    unittest.main()
