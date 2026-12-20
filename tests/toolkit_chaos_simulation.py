"""Cross the UE manifest, editable project, stage and browser boundaries."""

import json
import os
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import chaos_cloth, chaos_fields, unreal_project
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene


class NativeReaders(unittest.TestCase):
    def test_explicit_plugins_and_no_project_relative_dll(self):
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, clear=True):
            folder = Path(tmp).resolve()
            project = folder / "game/Game.uproject"
            self.assertEqual(len(unreal_project._editor_bridges(project)), 1)
            path = folder / "SchwartzCloth.uplugin"
            path.touch()
            os.environ["SCHWARTZ_CLOTH_PLUGIN"] = str(path)
            flags = unreal_project._editor_bridges(project)
            self.assertEqual(flags[0], "-PLUGIN=" + str(path))
            self.assertIn("SchwartzCloth", flags[1])
            with self.assertRaises(ValueError):
                unreal_project._editor_bridges(folder / "Game.uproject")
            os.environ["SCHWARTZ_CLOTH_PLUGIN"] = path.name
            with self.assertRaises(ValueError):
                unreal_project._editor_bridges(project)


class Fields(unittest.TestCase):
    def test_units_exclusions_and_activation(self):
        raw = dict(
            name="Push",
            center=[-125, 20, 105],
            radius=180,
            force=71,
            impulse=850,
            active=False,
            linear=True,
            ignored=["o"],
        )
        owner = dict(name="Owner", physics={})
        target = dict(name="Target", physics={"ignore_radial_impulse": True})
        doc = dict(actors=[owner, target], chaos={})
        issues = []
        result = chaos_fields.attach(
            dict(fields=[raw, raw]), [({"name": "o"}, owner)], doc, issues, Counter()
        )
        self.assertEqual(result, {"radial_fields": 1})
        self.assertIn("Duplicate", issues[0])
        fields = doc["chaos"]["fields"]
        self.assertAlmostEqual(fields[0]["force"], 0.71)
        row = chaos_fields.cook(
            fields, {a["name"]: a["physics"] for a in doc["actors"]}
        )[0]
        self.assertEqual(
            row,
            [
                "Push",
                [["Owner", 3], ["Target", 2]],
                -1.25,
                1.05,
                0.2,
                1.8,
                1,
                0,
                8.5,
                0,
            ],
        )
        with self.assertRaises(ValueError):
            chaos_fields.cook(fields, {"Other": {}})


class Panels(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.dest = self.root / "project"
        self.path = self.root / "scene.json"
        panel = dict(
            name="Banner",
            positions=[[0, 0, 200], [60, 0, 200], [0, 60, 200], [60, 60, 200]],
            indices=[0, 1, 2, 2, 1, 3],
            pins=[0, 1],
        )
        self.path.write_text(
            json.dumps(
                dict(
                    version=1,
                    actors=[],
                    meshes={},
                    cloth=[panel],
                    source=dict(
                        project="Cloth.uproject", map="/Game/Cloth", units="cm", up="Z"
                    ),
                )
            )
        )
        self.report = convert_scene(self.path, self.dest, 64)
        self.doc = read(self.dest / NAME)

    def test_packet_and_topology(self):
        world, pack, scene = assemble(self.dest, self.doc, self.root)
        self.assertEqual(len(world.items), 1)
        self.assertEqual(len(pack["materials"]), 1)
        self.assertEqual(self.report["stats"]["cloth_particles"], 4)
        self.assertEqual(self.report["stats"]["triangles"], 4)
        self.assertEqual(
            scene["chaos"]["cloth"][0][:12],
            ["Banner", 100, 0, 4, 6, 2, 0, 0, 0, 0, 2, 0],
        )
        panel = self.doc["chaos"]["cloth"][0]
        for change in (
            dict(indices=[0, 1, 2]),
            dict(pins=[-1]),
            dict(pins=[1, 1]),
            dict(indices=[0, 1, 2, 2, 1, 3, 2, 1, 0]),
            dict(indices=[0, 0, 2, 2, 1, 3]),
        ):
            with self.assertRaises(ValueError):
                chaos_cloth.geometry({**panel, **change}, 0)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "enable browser tests"
    )
    def test_compiled_cloth_pin_and_gravity(self):
        build(self.dest, agent=True)
        page = self.dest / ".schwartz/index.html"
        result = run_browser(
            {
                "mode": "playtest",
                "html": str(page),
                "width": 240,
                "height": 136,
                "steps": [
                    {
                        "frames": 28,
                        "clothWind": ["Banner", 0, 0, 1],
                        "expect": {
                            "cloth.Banner.0.y": 2,
                            "cloth.Banner.2.y": {"max": 1.85},
                        },
                    }
                ],
                "output": str(self.root),
            },
            self.root,
        )
        self.assertTrue(result["passed"], result["steps"])


if __name__ == "__main__":
    unittest.main()
