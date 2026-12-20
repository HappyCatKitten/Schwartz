"""Run with python3 -m unittest discover -s benchmarks/Parity -p test_motion_check.py."""
import json
from pathlib import Path
import unittest

import numpy as np

import motion_check as check

HERE = Path(__file__).parent
TRACK = dict(map="/Game/Parity/Street", lamp="PointLight_5", component="LightComponent0",
             fps=60, samples=1200, cameras=["CameraActor_0", "CameraActor_1"],
             cutFrames=[0, 810, 1320], lead=90)
LEVEL = "/Game/Parity/Street.Street:PersistentLevel."
EVENT = '[2026.01.01-00.00.00:001][ 10]LogCsvProfiler: Display: CSVEvent "CsvExecCommand : getall '
POSE = ("[2026.01.01-00.00.00:002][ 10]0) PlayerCameraManager " + LEVEL +
        "PlayerCameraManager_2.CameraCachePrivate = (Timestamp=16.833334,POV=("
        "Location=(X=0,Y=0,Z=0),Rotation=(Pitch=0,Yaw=-90,Roll=0),FOV=90,DesiredFOV=30,"
        "AspectRatio=1.777778,ProjectionMode=Perspective,PostProcessSettings=(),"
        "OffCenterProjectionOffset=(X=0,Y=0),OverscanResolutionFraction=1,CropFraction=1,"
        "AsymmetricCropFraction=(X=1,Y=1,Z=1,W=1)))")
LOG = "\n".join([
    "LogInit: Command Line: -UseFixedTimeStep -fps=60 -FixedSeed -csvExecCmds=1011:getall",
    EVENT + 'PlayerCameraManager CameraCachePrivate" [Frame 1011]', POSE,
    EVENT + 'PointLightComponent Intensity" [Frame 1011]',
    "[ 10]0) PointLightComponent " + LEVEL + "PointLight_4.LightComponent0.Intensity = 9",
    "[ 10]1) PointLightComponent " + LEVEL + "PointLight_5.LightComponent0.Intensity = 0.055",
])


def read(name, suffix):
    return json.loads((HERE / f"{name}-{suffix}.json").read_text())


def fixture(name="street"):
    measured = read(name, "motion")
    data = json.loads((check.HERE / f"{name}-replay.json").read_text())
    first = measured["timing"]["csvFrameZero"]
    runtime = dict(poses={s["csvEvent"]: s["cache"] for s in measured["samples"]},
                   lights={s["frame"]+first: s["measuredCd"] for s in measured["lamp"]["checks"]},
                   systemSize=[1920, 1080], viewport=[1920, 1080], screenPercentage=100,
                   fixedSeedRequested=True, fixed60Requested=True, dynamicResolutionMode=0)
    track = dict(TRACK, cutFrames=[0, 810 if name == "street" else 690, 1320])
    return measured, [name, track, data, runtime, measured["timing"]["shift"], {}]


class QueryTests(unittest.TestCase):
    def test_scoped_live_records_and_wrap(self):
        r = check.read_log(LOG, TRACK)
        self.assertEqual(list(r["poses"]), [1011])
        self.assertEqual(r["lights"], {1011: .055})
        self.assertTrue(r["fixedSeedRequested"] and r["fixed60Requested"])
        pose = r["poses"][1011]
        self.assertEqual(pose["hfovDeg"], 90)
        clip = check.equivalent(pose)
        np.testing.assert_allclose(clip @ [1, 0, -1, 1], [1, 0, .770049, 1], atol=1e-5)
        np.testing.assert_allclose(clip @ [0, 9/16, -1, 1], [0, 1, .770049, 1], atol=1e-5)

    def test_no_fake_measurements(self):
        for log in (LOG.replace(POSE, ""), POSE, LOG.replace("Street.", "Bridge."),
                    LOG.replace("[ 10]0) Player", "[ 11]0) Player"),
                    LOG.replace(POSE, POSE + "\n" + POSE),
                    LOG.replace("OffCenterProjectionOffset=(X=0", "OffCenterProjectionOffset=(X=.1"),
                    LOG.replace("FOV=90", "FOV=nan"), LOG.replace("ProjectionMode=Perspective", "")):
            with self.assertRaises(ValueError):
                check.read_log(log, TRACK)


class ReplayTests(unittest.TestCase):
    def test_both_reports_recompute(self):
        for name in ("street", "bridge"):
            expected, args = fixture(name)
            actual = check.compare(*args)
            self.assertTrue(actual["matchedAtSampledFrames"])
            self.assertFalse(actual["matrices"]["nativeUeGpuMatrixObserved"])
            self.assertEqual(len(actual["samples"]), 48)
            self.assertEqual(len(actual["lamp"]["checks"]), 13)
            for key in ("maximum", "lamp", "timing", "cut", "limits"):
                self.assertEqual(actual[key], expected[key])
            for new, old in zip(actual["samples"], expected["samples"]):
                np.testing.assert_allclose(new["equivalentClip"], old["equivalentClip"], atol=1e-10)

    def test_no_registration_or_missing_data(self):
        _, args = fixture()
        args[4] += 1
        with self.assertRaisesRegex(ValueError, "command numbers"):
            check.compare(*args)
        _, args = fixture()
        args[3]["viewport"] = [1280, 720]
        with self.assertRaisesRegex(ValueError, "viewports"):
            check.compare(*args)
        _, args = fixture()
        args[2]["samples"][0]["cameraLE"] = "0"*48
        with self.assertRaisesRegex(ValueError, "browser sample"):
            check.compare(*args)

    def test_mismatch_and_lamp_boundaries(self):
        _, args = fixture()
        runtime = args[3]
        origin = args[1]["lead"] + args[4]
        runtime["poses"][origin]["positionCm"][0] += .2
        runtime["poses"][origin+1]["rotationDeg"][2] += .1
        runtime["poses"][origin+720]["timestamp"] += 1/60
        runtime["poses"][origin+1199]["hfovDeg"] += 1
        del runtime["lights"][origin+431]
        result = check.compare(*args)
        self.assertFalse(result["matchedAtSampledFrames"])
        self.assertEqual(result["outsideLimits"], [0, 1, 720, 1199])
        self.assertEqual(result["lamp"]["missingFrames"], [431])
        self.assertFalse(result["lamp"]["matched"])

    def test_bad_light_is_independent_of_camera_tolerance(self):
        _, args = fixture()
        args[3]["lights"][args[1]["lead"] + args[4] + 510] = 0
        result = check.compare(*args)
        self.assertFalse(result["matchedAtSampledFrames"])
        self.assertEqual(result["outsideLimits"], [])
        self.assertFalse(result["lamp"]["matched"])


if __name__ == "__main__":
    unittest.main()
