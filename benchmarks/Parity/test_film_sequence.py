"""Exercise the streaming encoder with real files in a private, disposable stage."""
import hashlib
import pathlib
import tempfile
import time
import unittest
from unittest.mock import Mock, patch
from PIL import Image, ImageDraw

import film_sequence as film


class TestFilm(unittest.TestCase):
    def test_schedule(self):
        for name in film.NAMES:
            args = film.command(name, 0, 1200, 1)
            self.assertLess(len(" ".join(args)), 14000)
            self.assertIn("-csvCaptureFrames=1318", args)
            commands = args[-1].removeprefix("-csvExecCmds=").split(",")
            self.assertEqual(len(commands), 1200)
            self.assertEqual(commands[0], "90:shot")
            self.assertEqual(commands[-1], "1289:shot")
            self.assertNotIn("-csvGpuStats", args)
        for start, stop in ((2, 1), (-1, 200), (0, 1201), (88, 88)):
            with self.assertRaises(ValueError):
                film.command("street", start, stop, 1)

    def test_early_exit(self):
        with tempfile.TemporaryDirectory() as td:
            p = pathlib.Path(td) / "ScreenShot00000.png"
            p.write_bytes(b"partial"*20)
            with self.assertRaisesRegex(RuntimeError, "Ended without"):
                film.wait_frame(p, Mock(**{"poll.return_value": 0}), time.monotonic()+1)
            with self.assertRaisesRegex(RuntimeError, "Timed out"):
                film.wait_frame(p, Mock(), time.monotonic()-1)
            with patch.object(film.shutil, "disk_usage", return_value=Mock(free=2**20)):
                with self.assertRaisesRegex(ValueError, "200 MiB"):
                    film.wait_frame(p, Mock(), time.monotonic()+1)

    def test_available_ram(self):
        with patch.object(film.Path, "is_file", return_value=True), \
                patch.object(film.Path, "read_text", return_value="MemAvailable: 6000 kB\n"), \
                patch.object(film.shutil, "disk_usage", return_value=Mock(free=2**31)):
            with self.assertRaisesRegex(ValueError, "2.45 GiB"):
                film.check_resources(pathlib.Path.cwd())

    @unittest.skipUnless(film.shutil.which("ffmpeg"), "Requires ffmpeg with libx264")
    def test_encode(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            folder = root/"capture"
            folder.mkdir()
            movie = root/"test.mp4"
            other = folder/"other.png"
            other.write_bytes(b"unchanged")
            expected = []
            for i in range(3):
                img = Image.new("RGB", (1920, 1080), (12, 3, 5))
                ImageDraw.Draw(img).rectangle((20*i, 200, 300, 600), fill=(240, 13, 0))
                img.save(folder/f"ScreenShot{i:05d}.png")
                expected.append(hashlib.sha256(img.tobytes()).hexdigest())
            actual = film.encode(movie, folder, len(expected), Mock(**{"wait.return_value": 0}),
                                 time.monotonic()+30)
            self.assertEqual(actual, expected)
            self.assertTrue(movie.stat().st_size>1000)
            self.assertEqual(other.read_bytes(), b"unchanged")
            self.assertEqual([other], list(folder.iterdir()))

    def test_blank(self):
        stream = film.BytesIO()
        Image.new("RGB", (1920,1080)).save(stream, format="PNG")
        with self.assertRaisesRegex(ValueError, "Blank"):
            film.inspect_png(stream.getvalue())


if __name__ == "__main__":
    unittest.main()
