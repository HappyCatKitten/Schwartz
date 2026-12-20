"""Motion, collision, lamp and browser evidence tests for Lower Sector."""
import json
import math
import os
from pathlib import Path
import struct
import unittest

import numpy as np

import route
import route_check as check
from lower_inputs import SIZE, sc_projection

HERE = Path(__file__).parent
ROUTES = [
    ("street", route.STREET, 720, 431, 589),
    ("bridge", route.BRIDGE, 600, 734, 920),
]


class PathTests(unittest.TestCase):
    def test_two_independent_shots(self):
        for name, origin, edit, on, off in ROUTES:
            frames = [route.sample(i, name) for i in range(1200)]
            self.assertEqual(frames[0]["camera"], list(origin))
            self.assertEqual([i for i, f in enumerate(frames) if f["cut"]], [0, edit])
            self.assertEqual([i for i, f in enumerate(frames) if f["light"]], list(range(on, off)))
            camera = np.array([s["camera"] for s in frames])
            self.assertTrue(np.isfinite(camera).all())
            self.assertTrue((camera[:, 5] == route.FOV).all())
            delta = np.delete(np.diff(camera, axis=0), edit - 1, 0) * route.FPS
            self.assertLess(np.linalg.norm(delta[:, :3], axis=1).max(), 13)
            self.assertLess(np.linalg.norm(delta[:, 3:5], axis=1).max(), math.radians(52))
            self.assertGreater(math.dist(camera[edit - 1, :3], camera[edit, :3]), 10)
            for shot in route._SHOTS[name]:
                for frame, x, y, z, yaw, pitch in shot:
                    expected = [x, y, z, math.radians(yaw), math.radians(pitch)]
                    np.testing.assert_allclose(camera[frame, :5], expected, atol=1e-12)

    def test_bad_arguments(self):
        for frame in (-1, 1200, 0.2, True, None, "88"):
            with self.assertRaises(ValueError):
                route.sample(frame)
        with self.assertRaises(ValueError):
            route.sample(0, "missing")

    def test_point_triangle_distance(self):
        tri = [[0, 0, 0], [3, 0, 0], [0, 3, 0]]
        faces = np.array([tri, tri, tri, [tri[0], tri[1], tri[1]], [tri[0]] * 3], float)
        points = np.array([[1, 1, 2], [2, 2, 0], [-4, -3, 0], [2, 0, 3], [3, 4, 0]], float)
        np.testing.assert_allclose(check.distance(points, faces), [2, math.sqrt(0.5), 5, 3, 5])

    def test_crossing_between_clear_samples_excludes_edits(self):
        poses = [dict(camera=[0, 0, z], cut=i == 0) for i, z in enumerate((-1, 1))]
        wall = np.array([[[-1, -1, 0], [1, -1, 0], [0, 2, 0]]], float)
        values, actors = check.clearance(poses, wall, np.array([37]))
        self.assertLess(values[1], 0)
        self.assertEqual(actors.tolist(), [0, 37])
        poses[1]["cut"] = True
        values, _ = check.clearance(poses, wall, np.array([37]))
        self.assertGreaterEqual(values.min(), check.RADIUS_M)

    def test_segment_not_infinite_ray(self):
        poses = [dict(camera=np.array(route.LAMP) + [0, 0, z], light=i > 0)
                 for i, z in enumerate((2, 2, 0.5, -2))]
        face = np.array([[[-1, -1, 1], [1, -1, 1], [0, 1, 1]]], float) + route.LAMP
        self.assertEqual(check.visible(poses, face).tolist(), [1])
        for pose in poses:
            pose["light"] = False
        self.assertEqual(check.visible(poses, face).size, 0)


class EvidenceTests(unittest.TestCase):
    def test_actual_projection_and_pose(self):
        for name, origin, edit, on, off in ROUTES:
            data = json.loads((HERE / f"{name}-replay.json").read_text())
            meta = data["meta"]
            self.assertEqual(meta["origin"], list(origin))
            self.assertEqual(meta["frames"], route.FRAMES)
            self.assertEqual(meta["fps"], route.FPS)
            self.assertEqual(meta["size"], SIZE.tolist())
            self.assertEqual(meta["backend"], "webgpu")
            self.assertEqual(meta["lamp"]["position"], list(route.LAMP))
            self.assertAlmostEqual(meta["lamp"]["power"], 66.29015114878)
            marks = [s["frame"] for s in data["samples"]]
            self.assertEqual(len(set(marks)), 48)
            self.assertEqual(marks, sorted(marks))
            self.assertTrue({0, 1, edit - 1, edit, on - 1, on, off - 1, off, 1198, 1199} <= set(marks))
            for s in data["samples"]:
                f = s["frame"]
                pose = route.sample(f, name)
                self.assertEqual(s["cameraLE"], struct.pack("<6f", *pose["camera"]).hex())
                self.assertEqual(s["cameraLE"], struct.pack("<6f", *s["camera"]).hex())
                self.assertEqual(s["cut"], pose["cut"])
                self.assertEqual(s["lamp"], bool(pose["light"]))
                self.assertAlmostEqual(s["seconds"], f / 60)
                self.assertLess(abs(s["simulation"] - s["seconds"]), .0002)
                cpu = np.array(s["clip"]).reshape(4, 4).T
                gpu = np.array(s["gpuClip"]).reshape(4, 4).T
                px = np.array([(cpu[0] + cpu[3]) * 960, (cpu[3] - cpu[1]) * 540, cpu[3]])
                np.testing.assert_allclose(px, sc_projection(s["camera"]), atol=.01)
                np.testing.assert_equal(cpu[2:], gpu[2:])
                delta = gpu[:2] - cpu[:2]
                jitter = delta @ cpu[3] / (cpu[3] @ cpu[3])
                self.assertLess(abs(jitter * SIZE / 2).max(), .51)
                np.testing.assert_allclose(delta, np.outer(jitter, cpu[3]), atol=1e-5)

    def test_controlled_lamp(self):
        normal = json.loads((HERE / "street-replay.json").read_text())
        lamp = json.loads((HERE / "route-lamp.json").read_text())
        self.assertEqual(normal["meta"]["routeSha256"], lamp["route_sha256"])
        hashes = {s["frame"]: s["sha256"] for s in normal["captures"]}
        self.assertEqual([p["frame"] for p in lamp["pairs"]], [430, 431, 510])
        for pair in lamp["pairs"]:
            frame = pair["frame"]
            self.assertEqual(pair["normal"], hashes[frame])
            self.assertEqual(pair["control"] == pair["normal"], frame == 430)
            self.assertEqual(pair["fraction_max_channel_gt_16"] > .01, frame > 430)

    @unittest.skipUnless(os.environ.get("LOWER_WORKSPACE"), "requires Lower Sector stage")
    def test_cooked_geometry(self):
        actual = check.audit(Path(os.environ["LOWER_WORKSPACE"]) / "cooked")
        self.assertEqual(actual, json.loads((HERE / "route-clearance.json").read_text()))

    def test_timing_scope_and_quantiles(self):
        for name, *_ in ROUTES:
            evidence = json.loads((HERE / f"{name}-replay.json").read_text())
            timing = json.loads((HERE / f"{name}-timing.json").read_text())
            self.assertEqual(timing["meta"], evidence["meta"])
            self.assertNotIn("captures", timing)
            values = np.asarray(timing["times"])
            self.assertEqual(values.shape, (route.FRAMES, 3))
            self.assertTrue((values >= 0).all())
            np.testing.assert_allclose(values[:, :2].sum(1), values[:, 2])
            self.assertLessEqual(values[:, 2].sum(), timing["wall"] + .01)
            for column, key in enumerate(timing["columnNames"]):
                sorted_values = np.sort(values[:, column])
                for metric, q in [("median", .5), ("p95", .95), ("p99", .99), ("worst", 1)]:
                    expected = sorted_values[math.ceil(q * len(values)) - 1]
                    self.assertAlmostEqual(expected, timing["summary"][key][metric])


if __name__ == "__main__":
    unittest.main()
