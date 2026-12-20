"""Exercise the headless Landscape mesh writer without an editor."""

import sys
import tempfile
import unittest
from array import array
from collections import Counter
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.assets import import_asset
from tools.agent.unreal_landscape import write_landscape


class Landscape(unittest.TestCase):
    def mesh(self, width, height, samples):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            glb = out / "ground.glb"
            data = write_landscape(glb, width, height, samples, [200, 50, 100])
            stage = out / "asset"
            stage.mkdir()
            info = import_asset(glb, stage, size=128)
            self.assertEqual(len(info["meshes"]), 1)
            with np.load(stage / "mesh0.npz") as mesh:
                p, ix = mesh["v"][:, :3], mesh["ix"]
            self.assertEqual(data["triangles"], len(ix))
            a, b, c = p[ix].transpose(1, 0, 2)
            area = np.cross(b - a, c - a)[:, 1]
            self.assertTrue(np.all(area > 0))
            self.assertAlmostEqual(area.sum(), 2 * (width - 1) * (height - 1))
            edges = Counter(
                tuple(sorted((i, j))) for tri in ix for i, j in zip(tri, np.roll(tri, 1))
            )
            self.assertTrue(all(n in (1, 2) for n in edges.values()))
            self.assertEqual(len(p) - len(edges) + len(ix), 1)
            return p, ix

    def test_exact_trim(self):
        width, height = 37, 29
        samples = array("H", [32768]) * (width * height)
        samples[17 * width + 6] = 33008
        samples[14 * width + 11] = 32700
        p, ix = self.mesh(width, height, samples)
        self.assertLess(len(p), width * height // 4)
        actual = np.zeros((height, width))
        actual[(p[:, 2] * 2).astype(int), (p[:, 0] / 2).astype(int)] = p[:, 1]
        expected = (np.array(samples, float).reshape(height, width) - 32768) / 128
        np.testing.assert_array_equal(actual, expected)
        sculpt = p[ix][np.any(p[ix][:, :, 1] != 0, axis=1)]
        self.assertLessEqual(np.ptp(sculpt[:, :, 0], axis=1).max(), 2)
        self.assertLessEqual(np.ptp(sculpt[:, :, 2], axis=1).max(), 0.5)

    def test_flat_and_border(self):
        samples = array("H", [32640]) * 35
        p, ix = self.mesh(7, 5, samples)
        self.assertEqual((len(p), len(ix)), (4, 2))
        self.assertTrue(np.all(p[:, 1] == -1))
        samples[-1] += 1
        self.assertEqual(len(self.mesh(7, 5, samples)[0]), 35)

    def test_bad_grid(self):
        with self.assertRaises(ValueError):
            write_landscape(None, 3, 5, [0] * 14, [100] * 3)
        with self.assertRaises(ValueError):
            write_landscape(None, 3, 5, [0] * 15, [0, 1, 1])


if __name__ == "__main__":
    unittest.main()
