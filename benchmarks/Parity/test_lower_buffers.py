"""CPU-only checks. Set LOWER_BUFFERS to replay captured WebGPU inputs."""
import json
import os
from pathlib import Path
import unittest

import numpy as np

import compare_buffers as compare
import lower_buffers as sc


def frame():
    # Orthogonal camera at the origin looking down -Z. Raw depth = .25 -> axial .5.
    return dict(position=[0, 0, 0, 0, 0, 60], engineEye=[0, 0, 0], taa=False,
                world=np.eye(4).ravel().tolist(), clip=np.eye(4).ravel().tolist())


class UnpackTests(unittest.TestCase):
    def test_exact_plane_order_and_length(self):
        raw = bytes(range(24)) + np.array([.25, 1], "<f4").tobytes()
        a, b, m, z = sc.planes(raw, 2, 1)
        self.assertEqual([a[0, 0, 0], b[0, 0, 0], m[0, 0, 0]], [0, 8, 16])
        np.testing.assert_array_equal(z, [[.25, 1]])
        for damaged in (raw[:-1], raw+b"x", raw[:-4]+np.float32(np.nan).tobytes(),
                        raw[:-4]+np.float32(-.1).tobytes()):
            with self.assertRaises(ValueError):
                sc.planes(damaged, 2, 1)

    def test_oct_normal_axes_and_fold(self):
        rg = np.array([[255, 128], [128, 255], [128, 128], [255, 255], [0, 0]], np.uint8)
        xyz = sc.unpack_normals(rg)
        expected = [[1, 0, 0], [0, 0, 1], [0, 1, 0], [0, -1, 0], [0, -1, 0]]
        np.testing.assert_allclose(xyz, expected, atol=.005)
        np.testing.assert_allclose(np.linalg.norm(xyz, axis=-1), 1, atol=1e-6)
        np.testing.assert_allclose(sc.normals_camera(np.eye(3), frame()["position"]),
                                   [[0, 1, 0], [-1, 0, 0], [0, 0, 1]])

    def test_linear_base_separates_ao(self):
        rgb = sc.linear_base(np.array([[0, 128, 255, 9]], np.uint8))
        np.testing.assert_allclose(rgb, [[0, .2168, 1]], atol=.0002)

    def test_half_rgba_no_display_conversion(self):
        raw = np.array([[2, 1], [3, 0], [98, 65504], [1, 1]], "<f2")
        rgb = compare.decode_half_gbra(raw.tobytes(), 2, 1)
        np.testing.assert_array_equal(rgb, [[[98, 2, 3], [65504, 1, 0]]])
        with self.assertRaisesRegex(ValueError, "payload"):
            compare.decode_half_gbra(raw.tobytes()[:-1], 2, 1)
        raw[1, 0] = np.inf
        with self.assertRaisesRegex(ValueError, "Nonfinite"):
            compare.decode_half_gbra(raw.tobytes(), 2, 1)


class ProjectionTests(unittest.TestCase):
    def test_metric_projection(self):
        z = np.array([[.25, .25, sc.SKY]], np.float32)
        axial, radial, error = sc.metric_depth(frame(), z)
        np.testing.assert_allclose(axial, [[.5, .5, 0]])
        np.testing.assert_allclose(radial, [[5/6, .5, 0]])
        self.assertLess(error, 1e-12)

    def test_pose_checks_subpixel_jitter(self):
        doc = frame()
        controls = [dict(schwartz_m=[0, 0, -.5], source_px=[960, 540]),
                    dict(schwartz_m=[.25, .25, -.5], source_px=[1200, 405])]
        original = dict(schwartz=doc["position"], projection=dict(landmarks=controls))
        self.assertEqual(sc.audit_pose(doc, original)["maxErrorPixels"], 0)
        doc["clip"][12] = .25/960
        doc["world"][12] = -.25/960
        with self.assertRaisesRegex(ValueError, "Non-zero shift"):
            sc.audit_pose(doc, original)
        doc["taa"] = True
        np.testing.assert_allclose(sc.audit_pose(doc, original)["offsetPixels"], [.25, 0])
        controls[1]["source_px"][0] += .2
        with self.assertRaisesRegex(ValueError, "Landmarks"):
            sc.audit_pose(doc, original)

    def test_spawn_mask_from_reference_only(self):
        camera = dict(ue=dict(position_cm=[0, 0, 0]),
                      ue_cm_to_pixel=[[1, 0, .5, 0], [0, 1, .5, 0], [0, 0, 1, 0]])
        radius = np.array([[1.25, 1.25, compare.MAX_HALF]])
        np.testing.assert_array_equal(compare.player_start_mask(radius, camera, [0, 0, 100]),
                                      [[True, False, False]])


class ComparisonTests(unittest.TestCase):
    def test_independent_coverage_accounting(self):
        a = np.array([0, 4, 0, 1.019, 1.021, 100.24, 100.26])
        b = np.array([65504, 65504, 3, 1, 1, 100, 100])
        shared, same, counts = compare.masks(a, b)
        self.assertEqual(counts["visibleUnion"], 6)
        self.assertEqual(counts["sharedDepthMiss"], 2)
        self.assertEqual(counts["unrealOnly"], 1)
        self.assertEqual(counts["schwartzOnly"], 1)
        self.assertEqual(counts["skyBoth"], 1)
        self.assertAlmostEqual(counts["coincidentFraction"], 2/6)
        np.testing.assert_array_equal(shared, [0, 0, 0, 1, 1, 1, 1])
        np.testing.assert_array_equal(same, [0, 0, 0, 1, 0, 1, 0])

    def test_ranking_only_counts_selected_actors(self):
        ids = np.array([1, 1, 1, 2, 2])
        selected = np.array([False, True, False, True, True])
        actors = [["x", "A", "first", "x1"], ["y", "B", "second", "y1"]]
        summary = compare.worst(ids, selected, actors, 1)
        self.assertEqual(summary, dict(pixels=3, actors=[dict(id=2, pixels=2, label="B", material="y1")]))
        self.assertEqual(compare.worst(ids, ~np.ones_like(selected), actors)["actors"], [])

    def test_correlations_and_angle(self):
        x = np.arange(5, dtype=np.float32)
        self.assertEqual(compare.pearson(x, 2-x), -1)
        self.assertIsNone(compare.pearson(x, np.ones_like(x)))
        normal = np.eye(3)
        degrees = compare.errors("normal", normal, [[1, 0, 0], [1, 0, 0], [0, 0, -1]])
        np.testing.assert_allclose(degrees, [0, 90, 180])
        base = np.array([[[0., 0, 0], [1, 1, 1]]])
        err = compare.errors("base", base, 1-base)
        m = compare.measure(base, 1-base, err, np.array([[True, True]]))
        self.assertEqual(m, dict(pearson=[-1, -1, -1], mean=1, median=1, p95=1))

    @unittest.skipUnless(os.environ.get("LOWER_BUFFERS"), "Optional WebGPU replay")
    def test_replay(self):
        root = Path(os.environ["LOWER_BUFFERS"])
        inputs = Path(os.environ.get("LOWER_INPUTS", sc.HERE/"lower-inputs.json"))
        source = json.loads(inputs.read_text())["cameras"]
        for name in sc.VIEWS:
            for folder, temporal in [(root, True), (root/"stable", False)]:
                report = sc.analyse(folder, name, source[name])
                self.assertEqual(report["frame"]["taa"], temporal)
                if report["sameRepeat"]:
                    self.assertTrue(all(report["sameRepeat"].values()))


if __name__ == "__main__":
    unittest.main()
