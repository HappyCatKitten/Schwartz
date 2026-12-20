"""Landscape GLB to physics profile, including compact editor borders."""

import math
import os
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent.assets import import_asset
from tools.agent.chaos_heightfield import cook, heightfield
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene
from tools.agent.unreal_fracture import box, glb
from tools.agent.unreal_landscape import write_landscape
from tools.surface_cook import World, actor


class TerrainCollision(unittest.TestCase):
    def setUp(self):
        self.placement = actor(1, 100, [4, 7, -2], [0, 90, 0], [2, 3, 4])
        self.quad = np.array([[0, 1, 0], [0, 2, 5], [2, 3, 5], [2, 4, 0]], dtype=float)

    def mesh(self, samples):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            glb = root / "terrain.glb"
            depth, width = samples.shape
            write_landscape(
                glb, width, depth, samples.flatten().tolist(), [200, 50, 100]
            )
            stage = root / "asset"
            stage.mkdir()
            info = import_asset(glb, stage, size=8)
            self.assertEqual(len(info["meshes"]), 1)
            with np.load(stage / "mesh0.npz") as mesh:
                return mesh["v"], mesh["ix"]

    def test_world_transform_and_order(self):
        # The first stored vertex need not be the origin. Rotate the offset,
        # keeping the scaled elevations local to the translated Y origin.
        points = self.quad[[2, 3, 0, 1]] + [3, 0, -4]
        result = heightfield(points, self.placement)
        np.testing.assert_allclose(
            result, [2, 2, -12, 7, -8, 4, 20, math.pi / 2, 3, 12, 6, 9]
        )

    def test_convert_rotated_landscape(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            samples = [32768, 32896, 32640, 32768, 32896, 32640]
            write_landscape(root / "grid.glb", 3, 2, samples, [100, 50, 100])
            # A positive 90-degree UE yaw becomes -90 degrees around Y.
            h = math.sqrt(0.5)
            terrain = {
                "cls": "Landscape",
                "mesh": "grid",
                "name": "Terrain_0",
                "label": "Hill Top",
                "settings": {"resolution": [3, 2]},
                "p": [400, -200, 700],
                "q": [0, 0, h, h],
                "s": [2, 3, 4],
            }
            write(
                root / "scene.json",
                {
                    "version": 1,
                    "source": {
                        "project": "UE",
                        "map": "/Game/Hills",
                        "units": "cm",
                        "up": "Z",
                    },
                    "meshes": {"grid": {"name": "grid", "file": "grid.glb"}},
                    "actors": [
                        {
                            **terrain,
                            "name": "Big",
                            "settings": {"resolution": [1001, 1000]},
                        },
                        terrain,
                        {**terrain, "name": "Other", "p": [800, 200, 100]},
                    ],
                },
            )
            dest = root / "converted"
            report = convert_scene(root / "scene.json", dest, size=8)
            self.assertEqual(report["stats"]["heightfields"], 1)
            self.assertEqual(report["stats"]["actors"], 3)
            self.assertIn("1M samples", str(report["warnings"]))
            self.assertIn("visual only", str(report["warnings"]))
            doc = read(dest / NAME)
            self.assertEqual(doc["chaos"]["heightfield"]["actor"], "Hill-Top-2")
            _, _, scene = assemble(dest, doc, root)
            np.testing.assert_allclose(
                scene["chaos"]["heightfield"],
                [3, 2, 4, 7, -2, 2, 1.5, -math.pi / 2, 0, 4, -4, 0, 4, -4],
            )

    def test_imported_patch_restores_entire_skirt(self):
        width, depth = 37, 29
        samples = np.full((depth, width), 32640)
        samples[17, 6] = 33008
        samples[14, 11] = 32700
        world = World()
        _, v, _ = world.mesh("ground", lambda: self.mesh(samples))
        self.assertLess(len(v), width * depth / 4)
        world.items.extend([actor(1, 101, [0, 0, 0]), self.placement])
        meta = [{"name": "Terrain", "first": 1, "count": 1}]
        config = {"actor": "Terrain", "resolution": [width, depth]}
        field = cook(config, world, meta)
        np.testing.assert_allclose(
            field[:8], [width, depth, 4, 7, -2, 4, 2, math.pi / 2]
        )
        np.testing.assert_allclose(
            np.reshape(field[8:], samples.shape), (samples - 32768) / 128 * 3
        )
        self.assertEqual(field, cook({"actor": "Terrain"}, world, meta))
        # A hole inside the patch must never become an inferred flat sample.
        with self.assertRaisesRegex(ValueError, "patch"):
            heightfield(np.delete(v, 12, axis=0), self.placement, [width, depth])

    def test_flat_and_border(self):
        samples = np.full((5, 7), 32640)
        plane, _ = self.mesh(samples)
        self.assertEqual(len(plane), 4)
        for width, depth in ((2, 2), (7, 5)):
            field = heightfield(plane, self.placement, [width, depth])
            self.assertEqual(field[:2], [width, depth])
            self.assertEqual(field[5] * (width - 1), 24)
            self.assertEqual(field[6] * (depth - 1), 8)
            self.assertEqual(field[8:], [-3.0] * (width * depth))
        samples[-1, -1] = 32896
        full, _ = self.mesh(samples)
        self.assertEqual(len(full), 35)
        self.assertEqual(heightfield(full, self.placement)[8:], [-3.0] * 34 + [3.0])

    def test_invalid_profiles(self):
        for size in ([2, 500001], [1, 4], [2.0, 2], [True, 4], [2], "4", [3, 4]):
            with self.subTest(size=size), self.assertRaises(ValueError):
                heightfield(self.quad, self.placement, size)
        for col, value in ((6, 5), (8, -5), (7, math.nan), (9, -1), (10, 0)):
            placement = self.placement.copy()
            placement[col] = value
            with self.subTest(col=col), self.assertRaises(ValueError):
                heightfield(self.quad, placement)
        for points in (self.quad[[0, 0, 2, 3]], self.quad + math.inf, self.quad[:3]):
            with self.assertRaises(ValueError):
                heightfield(points, self.placement)
        skew = self.quad.copy()
        skew[3, 0] = 1.8
        with self.assertRaisesRegex(ValueError, "uniformly"):
            heightfield(skew, self.placement, [2, 2])
        for column, value in ((3, 1_000_001), (9, 1e-8), (10, 300_000)):
            placement = self.placement.copy()
            placement[column] = value
            with self.assertRaisesRegex(ValueError, "runtime"):
                heightfield(self.quad, placement)

    def test_actor_link(self):
        world = World()
        world.items.append(self.placement)
        metadata = [{"name": "Ground", "first": 0, "count": 1}]
        for config in (None, {}, {"actor": "Missing"}, {"actor": "Ground"}):
            with self.assertRaises(ValueError):
                cook(config, world, metadata)
        metadata[0]["count"] = 2
        with self.assertRaisesRegex(ValueError, "one original mesh"):
            cook({"actor": "Ground"}, world, metadata)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_browser_contacts_and_finite_edges(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            samples = np.full((7, 11), 32832)
            samples[2:5, 4:7] += 128
            write_landscape(
                root / "grid.glb", 11, 7, samples.flatten().tolist(), [100] * 3
            )
            vertices, faces = box([-25] * 3, [25] * 3)
            payload, _ = glb({"vertices": vertices, "faces": faces})
            (root / "block.glb").write_bytes(payload)
            h = math.sqrt(0.5)
            terrain = {
                "cls": "Landscape",
                "mesh": "grid",
                "name": "Terrain",
                "settings": {"resolution": [11, 7]},
                "p": [300, -500, 150],
                "q": [0, 0, h, h],
            }
            # Local rows run along world -X after the yaw. The three
            # footprints sit on row 3, between rows 0 and 1, and off-grid.
            blocks = [
                {
                    "name": name,
                    "cls": "StaticMeshActor",
                    "mesh": "block",
                    "p": [x, 0, 500],
                    "physics": {
                        "simulate": True,
                        "mass_kg": 1,
                        "shape": "box",
                        "half": [25] * 3,
                        "restitution": 0,
                    },
                }
                for name, x in (("High", 0), ("Low", 250), ("Outside", 500))
            ]
            write(
                root / "scene.json",
                {
                    "version": 1,
                    "source": {
                        "project": "UE",
                        "map": "/Game/Hills",
                        "units": "cm",
                        "up": "Z",
                    },
                    "meshes": {
                        key: {"name": key, "file": key + ".glb"}
                        for key in ("grid", "block")
                    },
                    "actors": [terrain, *blocks],
                },
            )
            dest = root / "converted"
            convert_scene(root / "scene.json", dest, size=8)
            result = run_browser(
                {
                    "mode": "playtest",
                    "html": build(dest, agent=True)["html"],
                    "steps": [
                        {
                            "frames": 180,
                            "expect": {
                                "body.High.y": {"min": 3.2, "max": 3.3},
                                "body.Low.y": {"min": 2.2, "max": 2.3},
                                "body.Outside.y": {"max": -1},
                                "peakContacts": {"min": 1},
                            },
                        }
                    ],
                    "output": str(root),
                    "width": 240,
                    "height": 136,
                },
                root,
            )
            self.assertTrue(result["passed"], str(result["steps"])[:2000])


if __name__ == "__main__":
    unittest.main()
