"""Projection and input regressions. Run directly with Python 3."""

import json
import math
import os
import tempfile
import unittest
from pathlib import Path

import numpy as np
from scipy.spatial.transform import Rotation

import lower_inputs as audit


class ProjectionTests(unittest.TestCase):
    def setUp(self):
        self.ue = audit.ue_projection([0, 0, 0], np.eye(3), 90)
        self.vfov = math.degrees(2 * math.atan(9 / 16))
        self.base = [0, 0, 0, math.pi / 2, 0, self.vfov]
        self.xyz = np.array([[200, 0, 0], [200, 100, 0], [200, -100, 75]], float)
        self.world = self.xyz[:, [0, 2, 1]] / 100

    def test_world_conventions(self):
        xy, z = audit.project(self.xyz, self.ue)
        np.testing.assert_allclose(xy, [[960, 540], [1440, 540], [480, 180]])
        np.testing.assert_allclose(z, [200] * 3)
        xy_sc, z_sc = audit.project(self.world, audit.sc_projection(self.base))
        np.testing.assert_allclose(xy_sc, xy, atol=1e-3)
        np.testing.assert_allclose(z_sc, z / 100, atol=1e-6)

    def test_perturbations_fail(self):
        def run(camera, measured=None):
            check = audit.Check(self.ue, audit.sc_projection(camera), measured)
            check.add("wall", "corner", self.xyz, self.world)
            return check.report()

        self.assertTrue(run(self.base)["passed"])
        self.assertFalse(run(self.base[:-1] + [90])["passed"])
        self.assertFalse(run([0, 0, 0.003] + self.base[3:])["passed"])
        rolled = Rotation.from_euler("x", -1, degrees=True).as_matrix()
        self.assertFalse(run(self.base, audit.ue_projection([0, 0, 0], rolled, 90))["passed"])

    def test_no_geometry_is_not_success(self):
        check = audit.Check(self.ue, audit.sc_projection(self.base))
        check.add("out", "behind", -self.xyz, -self.world)
        with self.assertRaisesRegex(ValueError, "No testable geometry"):
            check.report()

    def test_observations(self):
        line = (
            f"0) PlayerCameraManager {audit.PACKAGE}.MA_Mod03:PersistentLevel."
            "PlayerCameraManager_0.CameraCachePrivate = (TimeStamp=4.5,"
            "POV=(Location=(X=-7,Y=1.45,Z=120),Rotation=(Pitch=-13,Yaw=42,Roll=1),FOV=82))\n"
        )
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "camera.log"
            path.write_text("-ExecCmds=getall PlayerCameraManager CameraCachePrivate\n" + line)
            with self.assertRaisesRegex(ValueError, "Expected one"):
                audit.observations(path)
            path.write_text(line * 2)
            result = audit.observations(path)
            self.assertEqual(result[0]["position_cm"], [-7, 1.45, 120])
            self.assertEqual(result[1]["rotation_deg"], [-13, 42, 1])

    def test_engine_substitute_cannot_replace_asset(self):
        scene = {"actors": [{"cls": "StaticMeshActor", "name": "a", "mesh": "/Game/mesh"}]}
        with self.assertRaisesRegex(ValueError, "Missing map mesh"):
            audit.geometry(None, scene, [], {}, [], {}, {})

    @unittest.skipUnless(os.getenv("LOWER_WORKSPACE"), "Set LOWER_WORKSPACE for the full import")
    def test_real_stage(self):
        root = Path(os.environ["LOWER_WORKSPACE"])
        report = audit.audit(root)
        self.assertTrue(report["projection_passed"])
        self.assertEqual(
            report["lighting"]["counts"], {"RectLight": 9, "SpotLight": 1, "PointLight": 5}
        )
        self.assertEqual(report["lighting"]["extra_night_lights"], 17)
        self.assertEqual(report["geometry"]["verified_triangles"], 312326)
        self.assertEqual(report["geometry"]["mirrored_placements"], 144)
        for cam in report["cameras"].values():
            self.assertGreater(cam["projection"]["in_frustum_vertices"], 200000)
            self.assertEqual(len(cam["projection"]["landmarks"]), 12)
        self.assertNotIn(str(root), json.dumps(report, allow_nan=False))


if __name__ == "__main__":
    unittest.main()
