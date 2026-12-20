"""Run with python3 tests/bounce_cook.py and the showcase cooking dependencies."""
from pathlib import Path
import struct
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.bounce_cook import cook_bounce


class BounceCookTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.layer = {key: key + ".png" for key in "abc"}
        self.mat = [1., 1., 1., 0, 1., 1., 1., 1., 0, 0., 1., 1.]
        self.pack = dict(layers=[self.layer], materials=[self.mat])
        self.a = np.full((2, 2, 4), 255, np.uint8)
        self.b = np.zeros_like(self.a)
        self.c = np.zeros_like(self.a)
        self.c[:, :, 3] = 255

    def cook(self, side=1):
        for key, data in zip("abc", (self.a, self.b, self.c)):
            Image.fromarray(data).save(self.root / self.layer[key])
        table = cook_bounce(self.root, self.pack, side)
        self.assertEqual(struct.unpack_from("<II", table), (side, len(self.pack["materials"])))
        self.assertEqual(len(table), 8 + len(self.pack["materials"]) * (32 + 8 * side**2))
        desc = struct.unpack_from("<8f", table, 8)
        texels = np.frombuffer(table, "u1", side**2 * 8, 40).reshape(side, side, 8)
        return desc, texels

    def test_linear_filter_and_uniform_scalars(self):
        self.a[0] = [0, 0, 0, 0]
        self.b[:, :, :] = [4, 17, 200, 128]
        self.mat[10:] = [4, -2]
        desc, image = self.cook()
        self.assertEqual(desc[:2], (4, -2))
        np.testing.assert_array_equal(image[0, 0], [128, 128, 128, 128, 0, 0, 0, 255])

    def test_mask_is_linear_and_separate_from_tint(self):
        self.mat[8] = 2
        self.mat[0:3] = [.5, .25, 1]
        self.c = np.array([[[0, 0, 0, 77]]], np.uint8)
        desc, image = self.cook()
        self.assertEqual(desc[4:7], (.5, .25, 1.))
        np.testing.assert_array_equal(image[0, 0, :3], [77] * 3)
        self.assertEqual(image[0, 0, 7], 255)

    def test_correlated_albedo_and_metallic(self):
        # The white half is pure metal. Only the red half reflects diffuse light.
        self.a[0, :, :3] = [255, 0, 0]
        self.b[1, :, 3] = 255
        _, image = self.cook()
        np.testing.assert_array_equal(image[0, 0, :4], [255, 0, 0, 128])
        self.b[:, :, 3] = 255
        _, image = self.cook()
        np.testing.assert_array_equal(image[0, 0, :4], [255, 128, 128, 255])

    def test_cutouts_ignore_hidden_color_and_emission(self):
        self.mat[8:10] = [1, .62]
        self.a[0, :, :3] = [255, 0, 0]
        self.a[1, :, :3] = [0, 0, 255]
        self.b[0, :, 3] = 255
        self.c[0] = [0, 255, 0, 128]
        self.c[1] = [255, 0, 0, 170]
        desc, image = self.cook()
        self.assertEqual(desc[3], .5)
        np.testing.assert_array_equal(image[0, 0], [0, 0, 255, 0, 255, 0, 0, 128])
        self.c[:, :, 3] = 0
        _, image = self.cook()
        self.assertFalse(image.any())

    def test_emission_retains_faint_strips_in_top_left_coordinates(self):
        self.mat[7] = 37
        self.c = np.zeros((64, 64, 4), np.uint8)
        self.c[0, 63] = [255, 128, 0, 255]
        desc, image = self.cook(2)
        self.assertAlmostEqual(desc[2], 37 / 1024)
        np.testing.assert_array_equal(image[0, 1, 4:7], [255, 55, 0])
        self.assertEqual(np.count_nonzero(image[:, :, 4:7]), 2)

    def test_slots_and_constant_emission(self):
        self.pack["materials"].append([.25, .5, 1., -1, 0, 1, .5, 2, 0, 0, 1, 1])
        self.cook(4)
        blob = cook_bounce(self.root, self.pack, 4)
        offset = 8 + 32 + 4 * 4 * 8
        self.assertEqual(struct.unpack_from("<8f", blob, offset), (1, 1, 2, 0, .25, .5, 1, .5))
        self.assertEqual(blob[offset + 32:], bytes([255] * 4 + [64, 128, 255, 255]) * 16)
        self.assertEqual(blob, cook_bounce(self.root, self.pack, 4))

    def test_reject_oversized_or_invalid_input(self):
        for side in (-1, 0, 1., True, 3, 128):
            with self.subTest(side=side), self.assertRaises(ValueError):
                cook_bounce(self.root, self.pack, side)
        for index, value in [(0, -1), (2, float("nan")), (3, .5), (3, 2), (6, 1.5),
                             (7, -1), (8, .25), (9, 2), (10, -4097)]:
            row = self.mat.copy()
            row[index] = value
            with self.subTest(index=index), self.assertRaises(ValueError):
                cook_bounce(self.root, dict(layers=[self.layer], materials=[row]), 1)
        with self.assertRaises(ValueError):
            cook_bounce(self.root, dict(layers=[], materials=[self.mat] * 256), 64)
        self.layer["a"] = "../outside.png"
        with self.assertRaisesRegex(ValueError, "Outside"):
            cook_bounce(self.root, self.pack)


if __name__ == "__main__":
    unittest.main()
