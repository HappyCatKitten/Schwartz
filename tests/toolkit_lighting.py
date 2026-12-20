"""Numerical lightmap tests and an opt-in real browser capture round-trip."""

import importlib.util
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.lighting import bake, capture
from tools.surface_cook import World, box, actor, vertices


def room(lamp=False, wall=False):
    world = World()
    world.settings[2:4] = [90.0, 45.0]
    verts, ix = box(np.zeros(3), np.full(3, 0.5))
    world.mesh("box", lambda: vertices(verts, ix, 0))
    floor = actor(1, 100, [0, -0.1, 0], size=[8, 0.2, 8])
    world.items = [floor]
    if wall:
        world.items.append(actor(2, 100, [-1, 1, 0], size=[0.25, 2, 4], color=[0.9, 0.8, 0.7]))
    if lamp:
        world.items.append(actor(3, 15, [1.25, 2, 0], color=[0.1, 0.5, 1.0], energy=6, radius=8))
    pack = dict(
        version=1,
        materials=[[0.85, 0.72, 0.57, -1, 1, 0.5, 0, 0, 0, 0, 1, 1]],
        layers=[],
        lightmaps=[],
        instances=[],
        decals=[],
    )
    return world, pack


def floor_tile(world, pack, dest, layer=0):
    """Interior of the floor's upper face. Its UV1 is generated, not assumed."""
    row = pack["instances"][0]
    image = np.array(Image.open(dest / pack["lightmaps"][row["map"] + layer]))
    _, mesh, _ = world.meshes["box"]
    uv = mesh[mesh[:, 4] > 0.99, 8:10]
    u, v, su, sv = row["rect"]
    xy = (uv * [su, sv] + [u, v]) * image.shape[0]
    x0, y0 = np.ceil(xy.min(axis=0)).astype(int)
    x1, y1 = np.floor(xy.max(axis=0)).astype(int)
    return image[y0:y1, x0:x1]


@unittest.skipUnless(
    importlib.util.find_spec("xatlas") and importlib.util.find_spec("embreex"),
    "Install xatlas and embreex to exercise baking",
)
class StaticLighting(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.dest = Path(d.name)

    def test_sky_and_sun(self):
        world, pack = room()
        result = bake(world, pack, self.dest, resolution=64)
        self.assertEqual(result["layers"], 1)
        self.assertGreater(result["texels"], 500)
        top = floor_tile(world, pack, self.dest)
        self.assertGreater(len(top), 10)
        np.testing.assert_array_equal(top.min((0, 1)), [255, 255, 0, 255])
        np.testing.assert_array_equal(top.max((0, 1)), [255, 255, 0, 255])

    def test_shadow_and_diffuse_return(self):
        world, pack = room(wall=True)
        bake(world, pack, self.dest, samples=64)
        top = floor_tile(world, pack, self.dest)
        self.assertLess(top[..., 0].min(), 200)  # sky occlusion
        self.assertEqual(top[..., 1].min(), 0)  # wall casts full shadow
        self.assertEqual(top[..., 1].max(), 255)
        self.assertGreater(top[..., 2].max(), 55)  # single sun bounce
        self.assertLess(top[..., 3].min(), 230)  # local occlusion

    def test_instances_and_materials(self):
        world, pack = room(lamp=True, wall=True)
        world.items[1][7] = 35
        pack["instances"] = [{"id": 2, "refs": []}]
        old = world.meshes["box"][1].copy()
        result = bake(world, pack, self.dest, resolution=96, samples=32)
        self.assertEqual(result["receivers"], 2)
        self.assertTrue(result["local"])
        self.assertEqual(len(world.meshes), 1)
        self.assertEqual(len(pack["instances"]), 2)
        self.assertNotEqual(pack["instances"][0]["rect"], pack["instances"][1]["rect"])
        # UV0, handedness and material assignments must survive UV1 seams.
        new = world.meshes["box"][1]
        self.assertTrue(np.all((new[:, 8:10] >= 0) & (new[:, 8:10] <= 1)))
        cols = [*range(8), 10, 11]
        np.testing.assert_array_equal(
            np.unique(new[:, cols], axis=0), np.unique(old[:, cols], axis=0)
        )
        self.assertTrue(np.any((new[:, 8:10] > 0) & (new[:, 8:10] < 1)))
        for row in pack["instances"]:
            self.assertTrue(row["local"])
            self.assertIn("refs", row)
            self.assertEqual(row["map"], 0)

    def test_lamp_range_and_colour(self):
        world, pack = room(lamp=True)
        stats = bake(world, pack, self.dest, resolution=64)
        self.assertEqual(stats["lights"], 1)
        self.assertEqual(stats["layers"], 2)
        rgb = floor_tile(world, pack, self.dest, 1)
        r, g, b = rgb.max((0, 1))
        self.assertLess(r, g)
        self.assertLess(g, b)
        self.assertGreater(b, 55)
        self.assertGreater(b, rgb[..., 2].min())

    def test_dynamic_objects_and_glass(self):
        world, pack = room(lamp=True, wall=True)
        world.items[1][2] = 1024
        world.items[2][23] = 6
        world.items.append(actor(4, 100, [1, 0.9, 0]))
        world.items[-1][19] = 2
        stats = bake(world, pack, self.dest, resolution=32)
        self.assertEqual(stats["receivers"], 1)
        self.assertFalse(stats["local"])
        self.assertTrue(stats["warnings"])
        self.assertTrue(np.all(floor_tile(world, pack, self.dest)[..., 1] == 255))

    def test_budgets_and_validation(self):
        world, pack = room()
        for args in (
            {"resolution": 0},
            {"resolution": 1025},
            {"samples": -1},
            {"samples": 5.2},
            {"samples": 1025},
        ):
            with self.assertRaises(ValueError):
                bake(world, pack, self.dest, **args)
        world.items[0][2] = 1
        with self.assertRaisesRegex(ValueError, "No static"):
            bake(world, pack, self.dest)
        world.items[0][2] = 0
        world.meshes["box"][2][0, 0] = 200
        with self.assertRaisesRegex(ValueError, "Invalid surface mesh"):
            bake(world, pack, self.dest)

    def test_repeated_bake(self):
        world, pack = room(lamp=True, wall=True)
        bake(world, pack, self.dest, resolution=64)
        data = [(self.dest / p).read_bytes() for p in pack["lightmaps"]]
        world2, pack2 = room(lamp=True, wall=True)
        bake(world2, pack2, self.dest, resolution=64)
        self.assertEqual(data, [(self.dest / p).read_bytes() for p in pack2["lightmaps"]])
        self.assertEqual(json.dumps(pack), json.dumps(pack2))


class Captures(unittest.TestCase):
    def test_invalid_probe(self):
        for args in (
            {"edge": 127},
            {"samples": 0},
            {"position": [0, 1]},
            {"position": [float("inf"), 0, 0]},
        ):
            with self.assertRaises(ValueError):
                capture(Path(__file__), Path("unused"), **args)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_LIGHTING_PAGE"), "Set the path to a generated agent HTML"
    )
    def test_capture(self):
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "sky.scre"
            stats = capture(Path(os.environ["SCHWARTZ_LIGHTING_PAGE"]), output, samples=32)
            data = output.read_bytes()
            self.assertEqual(stats["levels"], 6)
            self.assertEqual(struct.unpack_from("<4s3I", data), (b"SCRE", 1, 1, 128))
            self.assertEqual(len(data), 48 + 48 * 132 * 132)
            rgbd = np.frombuffer(data[48:], "u1").reshape(264, 792, 4)
            self.assertGreater(rgbd[:, :, :3].max(), 0)
            self.assertGreater(rgbd[:, :, 3].max(), 0)


if __name__ == "__main__":
    unittest.main()
