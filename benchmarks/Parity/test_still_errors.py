"""Run with python3 -m unittest discover -s benchmarks/Parity -p test_still_errors.py."""
from hashlib import sha256
import gzip
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
from PIL import Image

import still_errors as m


class MetricTests(unittest.TestCase):
    def test_signed_direction_and_full_scale(self):
        delta = np.empty((8, 8, 3), dtype=np.int16)
        delta[:] = [-255, 255, 255]
        result = m.full(delta, m.rgb_sum(delta))
        self.assertEqual(result["maeRGB"], 255)
        self.assertEqual(result["rmse"], 255)
        self.assertEqual(result["psnrDb"], 0)
        self.assertEqual(result["signedRGB"], [-255, 255, 255])
        self.assertAlmostEqual(result["signedYCode"], 255*(1-2*.2126))
        self.assertEqual(result["blockMeanEnergyFraction"], 1)

    def test_no_error_and_checkerboard(self):
        d = np.zeros((8, 8, 3), np.int16)
        result = m.full(d, m.rgb_sum(d))
        self.assertEqual(result["changedPixels"], 0)
        self.assertIsNone(result["psnrDb"])
        self.assertIsNone(result["blockMeanEnergyFraction"])
        d[:] = np.where(np.indices((8, 8)).sum(axis=0) % 2, 1, -1)[..., None]
        self.assertEqual(m.full(d, m.rgb_sum(d))["blockMeanEnergyFraction"], 0)

    def test_display_endpoints(self):
        white = np.full((2, 2, 3), 255, np.uint8)
        self.assertAlmostEqual(m.calibration(white)["meanDisplayYIfSRGB"], 1)
        self.assertEqual(m.calibration(white)["whiteCodesRGB"], [4, 4, 4])
        self.assertEqual(m.calibration(white*0)["blackCodesRGB"], [4, 4, 4])

    def test_top_left_tile_coordinates_and_labels(self):
        d = np.zeros((4, 6, 3), np.int16)
        d[2:, 4:] = 80
        ids = (d[..., 0] > 0).astype(np.uint16)
        tiles = m.worst_tiles(d, m.rgb_sum(d), ids, [["x", "actor", "m", "surface"]], tile=2)
        self.assertEqual(tiles[0]["xyxy"], [4, 2, 6, 4])
        self.assertEqual(tiles[0]["maeRGB"], 80)
        self.assertEqual(tiles[0]["label"], "actor")
        self.assertEqual(tiles[1]["xyxy"], [0, 0, 2, 2])
        with self.assertRaises(ValueError):
            m.region(d, m.rgb_sum(d), [4, 0, 8, 1])

    def test_geometry_partition(self):
        labels = np.array([[[0, 0, 0], [32, 44, 58], [255, 55, 85]]], np.uint8)
        d = np.array([[[1, 1, 1], [3, 3, 3], [0, 0, 0]]], np.int16)
        report = m.coverage(labels, d, m.rgb_sum(d))
        self.assertEqual(report["coincident"]["fractionOfError"], .75)
        self.assertEqual(report["depthMiss"]["pixels"], 0)
        self.assertEqual(sum(v["pixels"] for v in report.values()), 3)
        labels[0, 0, 0] = 1
        with self.assertRaisesRegex(ValueError, "mask"):
            m.coverage(labels, d, m.rgb_sum(d))

    def test_material_aggregation(self):
        ids = np.array([[0, 1, 2, 3]])
        errors = np.array([[3, 9, 3, 9]])
        actors = [["", "", "", label] for label in ("A", "B", "A")]
        result = m.materials(ids, errors, actors)
        self.assertEqual(result[0], dict(material="A", pixels=2, maeRGB=3, fractionOfError=.75))


class FileTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_reject_partial_or_transparent_input(self):
        path = self.root/"image.png"
        Image.new("RGBA", (8, 8), (1, 2, 3, 0)).save(path)
        with self.assertRaisesRegex(ValueError, "opaque"):
            m.read_png(path, (8, 8))
        with self.assertRaisesRegex(ValueError, "PNG"):
            m.read_png(path)

    def test_gbuffer_byte_order_and_corruption(self):
        raw = bytes(16) + bytes([1, 2, 3, 4, 5, 6, 7, 8]) + bytes(8)
        path = self.root/"mini.gz"
        path.write_bytes(gzip.compress(raw))
        with patch.object(m, "SIZE", (2, 1)):
            np.testing.assert_array_equal(m.actor_ids(path, sha256(raw).hexdigest()), [[513, 1541]])
            with self.assertRaisesRegex(ValueError, "digest"):
                m.actor_ids(path, "wrong")

    def test_heatmaps_fixed_sign_and_values(self):
        d = np.array([[[-96]*3, [0]*3, [96]*3]], np.int16)
        m.write_maps(self.root, "Street", d, m.rgb_sum(d))
        with Image.open(self.root/"street-luma-error.png") as im:
            self.assertEqual(im.getpixel((0, 0)), (18, 180, 251))
            self.assertEqual(im.getpixel((2, 0)), (255, 138, 36))
        with Image.open(self.root/"street-rgb-error.png") as im:
            self.assertEqual(im.getpixel((0, 0)), im.getpixel((2, 0)))

    def test_repeats_are_optional_and_independent(self):
        path = self.root/"UE Street.png"
        Image.new("RGB", (8, 8)).save(path)
        a = np.zeros((8, 8, 3), np.uint8)
        self.assertIsNone(m.repeat_png(self.root, None, path.name, a))
        with self.assertRaisesRegex(ValueError, "independent"):
            m.repeat_png(self.root, self.root, path.name, a)
        other = self.root/"alternate"
        other.mkdir()
        (other/path.name).write_bytes(path.read_bytes())
        with patch.object(m, "read_png", return_value=(a, {})):
            result = m.repeat_png(self.root, other, path.name, a)
        self.assertEqual(result["measurements"]["changedPixels"], 0)

    def test_saved_accounting(self):
        doc = json.loads(Path(m.__file__).with_name("still-errors.json").read_text())
        for view in doc["views"].values():
            parts = list(view["geometry"].values())
            self.assertEqual(sum(p["pixels"] for p in parts), 1920*1080)
            self.assertAlmostEqual(sum(p["fractionOfError"] for p in parts), 1)
            mae = sum(p["pixels"] * p.get("maeRGB", 0) for p in parts) / (1920*1080)
            self.assertAlmostEqual(mae, view["full"]["maeRGB"])
            self.assertEqual(view["Schwartz"]["rgbaHash"], view["schwartzResetRepeat"]["sha256"])


if __name__ == "__main__":
    unittest.main()
