"""Exercise the browser toolkit on the real compiled starter. Run with python3 tests/toolkit_browser.py."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from PIL import Image

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE))

from tools.agent.project import NAME, new_project, project, write
from tools.agent.packager import build
from tools.agent.gallery import gallery, playtest_page, benchmark_page


class BrowserTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name).resolve()
        new_project(cls.root, "Browser tests")
        cls.html = build(cls.root, agent=True)["html"]

    def invoke(self, mode, status=0, **options):
        request = self.root / "request.json"
        data = dict(mode=mode, html=self.html, width=240, height=136, output=str(self.root))
        write(request, {**data, **options})
        result = subprocess.run(
            ["node", str(ENGINE / "tools/agent/browser.cjs"), str(request)],
            text=True,
            capture_output=True,
            timeout=180,
        )
        self.assertEqual(result.returncode, status, result.stderr + result.stdout)
        return json.loads(result.stdout)

    def test_inspection(self):
        def pixels(view, **options):
            result = self.invoke("inspect", angles=2, focus="core", view=view, **options)
            self.assertEqual(len(result["shots"]), 2)
            gallery(self.root, result, "</script><h1>Title</h1>")
            markup = (self.root / "index.html").read_text(encoding="utf-8")
            self.assertNotIn("<h1>Title</h1>", markup)
            self.assertIn(result["files"][0], markup)
            images = []
            for name in result["files"]:
                with Image.open(self.root / name) as image:
                    self.assertEqual(image.size, (240, 136))
                    self.assertTrue(any(lo < hi for lo, hi in image.convert("RGB").getextrema()))
                    images.append(image.tobytes())
            self.assertNotEqual(*images)
            return images[0]

        views = [pixels(v) for v in ("beauty", "wireframe", "normals")]
        self.assertEqual(len(set(views)), len(views))
        self.assertNotEqual(pixels("beauty", light="night"), views[0])
        self.assertIn("Unknown focus", self.invoke("inspect", status=2, focus="missing")["error"])

    def test_benchmark(self):
        result = self.invoke("benchmark", status=1, frames=10, targetFps=1e9)
        self.assertFalse(result["passed"])
        self.assertGreater(result["fps"], 0)
        self.assertIn("core", {row["name"] for row in result["objects"]})
        self.assertIn("solid", {row["name"] for row in result["shaders"]})
        self.assertGreater(result["buffers"]["vertexBytes"], 0)
        self.assertGreater(result["objects"][0]["meshBytes"], 0)
        self.assertTrue(result["resources"])
        self.assertEqual(len(result["frameTimes"]), 10)
        benchmark_page(self.root, result, "Test")
        self.assertIn("Shader passes", (self.root / "index.html").read_text(encoding="utf-8"))

    def test_objective(self):
        result = self.invoke(
            "playtest",
            steps=[
                {"frames": 20, "expect": {"grounded": True}},
                {"frames": 160, "forward": 1, "yaw": 0, "expect": {"collected": 1, "won": True}},
            ],
        )
        self.assertEqual(result["assertions"], 3)
        self.assertTrue(result["passed"])
        failed = self.invoke("playtest", status=1, steps=[{"expect": {"won": True}}])
        self.assertEqual(failed["steps"][0]["failed"][0]["name"], "won")
        playtest_page(self.root, failed, "Test")
        self.assertIn("won false", (self.root / "index.html").read_text(encoding="utf-8"))

    def test_wall(self):
        root = self.root / "barrier"
        new_project(root, "Fixed barrier")
        doc = project(root)
        doc["actors"].append(
            dict(name="wall", asset="box", at=[0, 1.5, 3], scale=[6, 3, 0.6], body="fixed")
        )
        write(root / NAME, doc)
        self.invoke(
            "playtest",
            html=build(root, agent=True)["html"],
            steps=[
                {
                    "frames": 100,
                    "forward": 1,
                    "yaw": 0,
                    "expect": {
                        "distance": {"min": 0.5, "max": 2.9},
                        "z": {"min": 3.1},
                        "collected": 0,
                    },
                }
            ],
        )

    @unittest.skipUnless(shutil.which("ffprobe"), "Install FFmpeg and ffprobe for cinema tests")
    def test_movie(self):
        result = self.invoke(
            "record",
            seconds=0.5,
            fps=12,
            path=[
                {"time": 0, "position": [3, 2, 4], "target": [0, 1, 0]},
                {"time": 0.2, "position": [2, 2, 3], "target": [0, 1, 0], "fov": 40},
                {"time": 0.5, "position": [0, 1, 3], "target": [0, 1, 0]},
            ],
        )
        film = self.root / result["files"][0]
        info = subprocess.check_output(
            ["ffprobe", "-v", "error", "-show_streams", "-of", "json", str(film)]
        )
        stream = json.loads(info)["streams"][0]
        self.assertEqual(stream["codec_name"], "h264")
        self.assertEqual(int(stream["nb_frames"]), 6)
        self.assertEqual(float(stream["duration"]), 0.5)


if __name__ == "__main__":
    unittest.main()
