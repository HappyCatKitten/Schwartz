"""Lossless reference registration before H.264 encoding."""
import tempfile
from pathlib import Path
import unittest

from PIL import Image

from frame_repeat import Reference


class Repeat(unittest.TestCase):
    def test_ref(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            with self.assertRaisesRegex(ValueError, "reference"):
                Reference(p, 421, 424)
            for i in range(3):
                Image.new("RGB", (1920, 1080), (i, i, i)).save(p / f"{i+421}.png")
            r = Reference(p, 421, 424)
            with self.assertRaisesRegex(RuntimeError, "before"):
                r.report()
            for i in range(3):
                r(i, (p / f"{i+421}.png").read_bytes())
            controls = r.report()["samples"]
            self.assertEqual(controls[1]["neighbors"], {"421": 1., "423": 1.})
            self.assertEqual(controls[1]["referenceRGB"], controls[1]["actualRGB"])
            self.assertTrue(all(c["changedPixels"] == c["rgbMAE"] == 0 for c in controls))
            other = Reference(p, 421, 422)
            other(0, (p / "423.png").read_bytes())
            row = other.report()["samples"][0]
            self.assertEqual(row["changedPixels"], 1920*1080)
            self.assertEqual(row["rgbMAE"], 2.)
            self.assertNotEqual(row["referenceRGB"], row["actualRGB"])


if __name__ == "__main__":
    unittest.main()
