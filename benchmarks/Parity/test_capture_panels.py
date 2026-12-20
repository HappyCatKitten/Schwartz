"""CPU checks for the emission panel comparator, independent of Playwright and WebGPU."""
import json
from pathlib import Path
import tempfile
import unittest

import numpy as np

import capture_panels as panels


def synthetic(candidate):
    frames = {}
    for phase in panels.PHASES:
        frame = frames[phase] = {key: np.zeros((48, 144, 4), np.uint8) for key in panels.PLANES}
        shift = 3 if phase in ("moving", "stopped") else 0
        for actor, band in ((41, slice(0, 68)), (42, slice(72 + shift, 140 + shift))):
            lit = phase != "noEmission"
            motion = 3 if phase == "moving" and actor == 42 else 0
            code = 247 if candidate and actor == 41 and lit else motion
            frame["identity"][:, band] = [actor, 0, 33 * lit, code]
            frame["base"][:, band] = [190, 110, 60, 220] if candidate or not lit else [40, 160, 255, 220]
            frame["display"][:, band, 2] = 220 * lit
            if actor == 41:
                frame["irradiance"][:, band] = [48, 96, 32, 72]
            elif candidate and lit:
                frame["irradiance"][:, band] = [19, 151, 255, 0]
    return frames


class PanelTests(unittest.TestCase):
    def setUp(self):
        self.before = synthetic(False)
        self.after = synthetic(True)

    def test_control_and_motion(self):
        stats = panels.compare(self.before, self.after)
        self.assertEqual(stats["stationary"]["unbaked"]["afterMAE"], 0)
        self.assertAlmostEqual(stats["stationary"]["baked"]["beforeMAE"], 395 / 3)
        self.assertEqual(stats["moving"]["unbaked"]["identityAlpha"], [3])

    def test_one_changed_albedo_code_is_rejected(self):
        self.after["stationary"]["base"][0, 1, 0] += 1
        with self.assertRaisesRegex(ValueError, "altered"):
            panels.compare(self.before, self.after)

    def test_stale_motion_label_is_rejected(self):
        for run in (self.before, self.after):
            run["stopped"]["identity"][0, 90, 3] = 3
        with self.assertRaisesRegex(ValueError, "motion record"):
            panels.compare(self.before, self.after)

    def test_missing_lit_result_is_rejected(self):
        self.after["stationary"]["display"].fill(0)
        with self.assertRaisesRegex(ValueError, "Blue light"):
            panels.compare(self.before, self.after)

    def test_changed_file_is_rejected_before_decode(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            name = "noEmission-display.png"
            meta = dict(version=1, width=384, height=224, motion=dict(moving=1, history=True, cut=False),
                        hashes={name: "0" * 64})
            (root / "capture.json").write_text(json.dumps(meta))
            (root / name).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "Checksum"):
                panels.read_capture(root)


if __name__ == "__main__":
    unittest.main()
