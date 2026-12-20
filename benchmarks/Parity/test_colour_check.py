"""CPU regressions for the Lower Sector code-value and calibration diagnostic."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import numpy as np

import colour_check as c


def solid(code):
    return np.full((8, 8, 3), code, np.uint8)


class TransferTests(unittest.TestCase):
    def test_reference_values_and_roundtrip(self):
        self.assertAlmostEqual(c.decode(.04045), .04045/12.92, places=14)
        self.assertAlmostEqual(c.encode(.0031308), .0031308*12.92, places=14)
        np.testing.assert_allclose(c.LINEAR[[0, 10, 11, 128, 255]],
                                   [0, .00303526983549, .00334653576390, .215860500114, 1],
                                   atol=1e-11, rtol=0)
        self.assertEqual(c.reference_curve()["grey18Code"], 118)
        self.assertEqual(c.reference_curve()["roundTripCodes"], 256)
        np.testing.assert_allclose(c.encode([-1, 0, 1, 2]), [0, 0, 1, 1])

    def test_endpoints_count_channels_separately(self):
        data = np.array([[[0, 15, 255], [0, 0, 0], [255, 255, 255]]], np.uint8)
        hit = c.endpoints(data)
        self.assertEqual(hit["black"], dict(codesRGB=[2, 1, 1], anyChannel=2, allChannels=1))
        self.assertEqual(hit["white"], dict(codesRGB=[1, 1, 2], anyChannel=2, allChannels=1))

    def test_mean_in_linear_light(self):
        im = solid(0)
        im[:, 4:] = 255
        np.testing.assert_allclose(c.meter(im), [[.5, .5, .5]])
        with self.assertRaisesRegex(ValueError, "blocks"):
            c.meter(im[1:])

    def test_meter_excludes_only_extremes(self):
        reference = np.hstack([solid(x) for x in (0, 15, 16, 239, 240, 255)])
        bias = c.paired_bias(reference, reference)
        self.assertEqual(bias["blocks"], 6)
        self.assertEqual(bias["validY"], 2)
        self.assertEqual(bias["validRGB"], [2]*3)
        self.assertEqual(bias["yEVP10P50P90"], [0, 0, 0])
        with self.assertRaisesRegex(ValueError, "interior"):
            c.paired_bias(solid(255), solid(255))

    def test_brighter_target_has_positive_bias(self):
        actual = c.paired_bias(solid(64), solid(128))
        expected = np.log2(c.LINEAR[128]/c.LINEAR[64])
        np.testing.assert_allclose(actual["yEVP10P50P90"], expected)
        np.testing.assert_allclose(actual["rgbMedianEV"], expected)


class SensitivityTests(unittest.TestCase):
    def test_histogram_pixel_order_and_identity(self):
        a = np.array([[[255, 0, 128], [3, 240, 1]]], np.uint8)
        b = np.array([[[1, 255, 128], [0, 230, 1]]], np.uint8)
        h = c.joint(a, b)
        self.assertEqual(h[0, 255, 1], 1)
        self.assertEqual(h[1, 0, 255], 1)
        self.assertEqual(h.sum(), 6)
        score = c.score(h, 0)
        self.assertEqual(score["maeRGB"], (254+255+3+10)/6)
        self.assertEqual(score["fractionCodesWorse"], 0)

    def test_hypothesis_can_hurt_another_view(self):
        views, counts = {}, {}
        originals = {"train": solid(200), "other": solid(100)}
        for name, target in originals.items():
            ref = solid(100)
            h = c.joint(ref, target)
            views[name] = dict(meter=c.paired_bias(ref, target), rawMAE=c.score(h, 0)["maeRGB"])
            counts[name] = h
        probe = c.sensitivity(views, counts, "train")["singleGain"]["hypothetical"]
        self.assertEqual(probe["train"]["maeRGB"], 0)
        self.assertGreater(probe["other"]["changeFromRawMAE"], 0)
        self.assertEqual(probe["other"]["fractionCodesWorse"], 1)
        np.testing.assert_array_equal(originals["train"], solid(200))

    def test_new_clipping_counts(self):
        h = c.joint(solid(220), solid(220))
        self.assertEqual(c.score(h, 2)["extraWhiteCodes"], 192)
        h = c.joint(solid(1), solid(1))
        self.assertEqual(c.score(h, -2)["extraBlackCodes"], 192)

    def test_reject_swapped_pinned_frames(self):
        with patch.object(c, "read_png", return_value=(solid(90), {"rgbaHash": "real"})):
            with self.assertRaisesRegex(ValueError, "UE capture"):
                c.measure(None, None, "different", "real")
            with self.assertRaisesRegex(ValueError, "Schwartz capture"):
                c.measure(None, None, "real", "different")

    def test_saved_report(self):
        report = json.loads(Path(c.__file__).with_name("colour-check.json").read_text())
        views = report["views"]
        self.assertGreater(len(views), 2)
        for key, view in views.items():
            self.assertEqual(view["pixels"], 1920*1080)
            for tests in report["sensitivityByAnchor"].values():
                for model in tests.values():
                    score = model["hypothetical"][key]
                    self.assertAlmostEqual(score["maeRGB"]-view["rawMAE"], score["changeFromRawMAE"])
                    self.assertTrue(0 <= score["fractionCodesWorse"] <= 1)


if __name__ == "__main__":
    unittest.main()
