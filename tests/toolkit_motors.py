"""Twist velocity drive extraction, SI conversion, and browser playback."""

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


def motor_constraint(twist="free", acceleration=True, mode="TWIST_AND_SWING"):
    drive = Record(
        angular_drive_mode=mode,
        twist_drive=Record(
            enable_velocity_drive=True,
            damping=80,
            max_force=100 if acceleration else 200000,
        ),
        angular_velocity_target=Record(x=0.5),
        acceleration_mode=acceleration,
        slerp_drive=Record(enable_velocity_drive=True),
    )
    profile = Record(
        linear_limit=Record(x_motion="locked", y_motion="locked", z_motion="locked"),
        cone_limit=Record(swing1_motion="locked", swing2_motion="locked"),
        twist_limit=Record(twist_motion=twist, twist_limit_degrees=35),
        angular_drive=drive,
    )
    component = Record(get_path_name=lambda: "Actor.Cube")
    joint = Record(
        get_constrained_components=lambda: (component, None, None, None),
        get_forward_vector=lambda: Record(x=1, y=0, z=0),
        get_right_vector=lambda: Record(x=0, y=1, z=0),
        get_world_location=lambda: Record(x=0, y=0, z=200),
        constraint_instance=Record(profile_instance=profile),
    )
    issues = set()
    return constraint(joint, "Drive", {"Actor.Cube": ["Rotor"]}, issues), issues


class Motors(unittest.TestCase):
    def test_force_mode_and_world_endpoint_order(self):
        raw, warnings = motor_constraint(acceleration=False)
        self.assertFalse(warnings)
        names = {"Rotor": "Rotor"}
        bodies = {"Rotor": {"mass": 1}}
        joint = chaos.import_joint(raw, names, bodies)
        self.assertEqual(joint["kind"], "hinge")
        self.assertEqual(chaos.motor_row(joint), ["Drive", -math.pi, 0.012, 20, 0])
        joint["a"], joint["b"] = None, "Rotor"
        self.assertEqual(chaos.motor_row(joint)[1], math.pi)

    def test_locked_twist_and_slerp_do_not_invent_motors(self):
        for raw, warnings in (
            motor_constraint("locked"),
            motor_constraint(mode="SLERP"),
        ):
            self.assertNotIn("twist_motor", raw)
            self.assertTrue(warnings)

    def test_invalid_motor_inputs(self):
        raw, _ = motor_constraint()
        for field, value in (
            ("damping", -1),
            ("max_force", -3),
            ("target_rps", math.inf),
            ("acceleration", 1),
        ):
            with self.subTest(field=field), self.assertRaises(ValueError):
                chaos.import_joint(
                    {**raw, "twist_motor": {**raw["twist_motor"], field: value}},
                    {"Rotor": "Rotor"},
                    {"Rotor": {"mass": 1}},
                )

    def convert(self, root, twist="limited"):
        output = root / "project"
        vertices, faces = box([-25] * 3, [25] * 3)
        (root / "cube.glb").write_bytes(glb({"vertices": vertices, "faces": faces})[0])
        raw, _ = motor_constraint(twist)
        write(
            root / "scene.json",
            {
                "version": 1,
                "source": {
                    "project": "Motor",
                    "map": "/Game/Drive",
                    "units": "cm",
                    "up": "Z",
                },
                "meshes": {"cube": {"name": "cube", "file": "cube.glb"}},
                "actors": [
                    {
                        "name": "Rotor",
                        "cls": "StaticMeshActor",
                        "p": [0, 50 if twist == "free" else 0, 200],
                        "mesh": "cube",
                        "physics": {
                            "shape": "box",
                            "half": [25] * 3,
                            "simulate": True,
                            "mass_kg": 1,
                            "gravity": False,
                        },
                    }
                ],
                "constraints": [raw],
            },
        )
        result = convert_scene(root / "scene.json", output, size=8)
        self.assertEqual(result["stats"]["motors"], 1)
        return output

    def test_cooked_drive_and_limit(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = self.convert(root)
            doc = read(dest / NAME)
            _, _, scene = assemble(dest, doc, root)
            self.assertEqual(
                scene["chaos"]["motors"], [["Drive", -math.pi, 120, 100, 1]]
            )
            self.assertAlmostEqual(scene["chaos"]["limits"][0][-3], math.radians(35))
            doc["chaos"]["joints"][0]["angular_limits"][0] = 0
            with self.assertRaisesRegex(ValueError, "movable"):
                assemble(dest, doc, root)

    def play(self, twist, steps):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = self.convert(root, twist)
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
            self.assertTrue(result["passed"], str(result["steps"])[:2000])

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_wasm_drive_reaches_angular_stop(self):
        self.play(
            "limited",
            [
                {
                    "frames": 6,
                    "expect": {"joint.Drive.twist": {"min": -0.4, "max": -0.08}},
                },
                {
                    "frames": 60,
                    "expect": {
                        "joint.Drive.twist": {"min": -0.63, "max": -0.59},
                        "joint.Drive.broken": False,
                    },
                },
            ],
        )

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_wasm_hinge_only_motor_moves_offset_mass(self):
        # A half revolution per second swings the initially horizontal arm up.
        self.play(
            "free",
            [
                {
                    "frames": 36,
                    "expect": {
                        "body.Rotor.y": {"min": 2.35, "max": 2.55},
                        "body.Rotor.speed": {"min": 1.1},
                    },
                },
                {
                    "frames": 30,
                    "expect": {
                        "body.Rotor.z": {"max": -0.35},
                        "joint.Drive.broken": False,
                    },
                },
            ],
        )


if __name__ == "__main__":
    unittest.main()
