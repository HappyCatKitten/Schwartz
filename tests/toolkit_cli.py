"""CLI integration. Set SCHWARTZ_TEST_BROWSER=1 to exercise WebAssembly and Chromium."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from PIL import Image

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb

COMMAND = Path(__file__).resolve().parents[1] / "schwartz"


class CommandTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.workspace = Path(temp.name).resolve()
        self.root = self.workspace / "Night shift"
        self.manifest = self.root / "schwartz.json"

    def invoke(self, *args, status=0, project=None):
        # Launch from outside the game so project-relative reads are tested too.
        cmd = [
            sys.executable,
            str(COMMAND),
            *args,
            "--project",
            str(project or self.root),
            "--json",
        ]
        result = subprocess.run(
            cmd, cwd=self.workspace, capture_output=True, text=True, timeout=600
        )
        diagnostic = f"{args}: {result.stdout[-1500:]} {result.stderr[-1500:]}"
        self.assertEqual(result.returncode, status, diagnostic)
        self.assertNotIn("Traceback", result.stderr, diagnostic)
        try:
            reply = json.loads(result.stdout)
        except ValueError:
            self.fail(f"Expected a single JSON response. {diagnostic}")
        self.assertIsInstance(reply, dict)
        self.assertIs(reply["ok"], status == 0, diagnostic)
        if status == 2:
            self.assertTrue(reply["error"], diagnostic)
        else:
            command = " ".join(args[:2]) if args[0] in ("library", "lighting") else args[0]
            self.assertEqual(reply["command"], command)
        return reply

    def create(self, *options):
        return self.invoke("new", self.root.name, *options, project=self.workspace)

    def test_new_starter_and_existing_directory(self):
        result = self.create("--title", "Montréal • 夜")
        self.assertEqual(Path(result["project"]), self.root)
        self.assertEqual(result["manifest"], self.manifest.name)
        doc = self.invoke("list")
        self.assertEqual(doc["title"], "Montréal • 夜")
        self.assertEqual(result["actors"], len(doc["actors"]))
        self.assertTrue({"pickup", "goal"} <= {actor.get("action") for actor in doc["actors"]})
        steps = json.loads((self.root / "playtest.json").read_text())
        self.assertTrue(any(step.get("expect", {}).get("won") for step in steps))
        before = self.manifest.read_bytes()
        self.invoke("new", self.root.name, "--empty", status=2, project=self.workspace)
        self.assertEqual(before, self.manifest.read_bytes())

    def test_import_placement_and_removal(self):
        self.create("--empty")
        self.assertFalse((self.root / "playtest.json").exists())
        doc = self.invoke("list")
        self.assertEqual({actor["name"] for actor in doc["actors"]}, {"floor", "start"})
        obj = self.root / "Mesh panel.obj"
        obj.write_text("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n")
        original = self.invoke("import", obj.name, "--name", "panel", "--size", "16")
        self.assertEqual(original["triangles"], 2)
        mesh = Path(original["directory"]) / "mesh0.npz"
        saved = mesh.read_bytes()
        self.invoke("import", obj.name, "--name", "panel", status=2)
        self.invoke("optimise", "panel", "--size", "8", "--ratio", "1")
        placed = self.invoke(
            "place",
            "panel",
            "--name",
            "sign",
            "--at",
            "-1,2,-3",
            "--rotation",
            "-10,-45,15",
            "--body",
            "fixed",
            "--background",
        )
        self.assertEqual(placed["actor"]["at"], [-1, 2, -3])
        self.assertEqual(placed["actor"]["rotation"], [-10, -45, 15])
        self.invoke("place", "box", "--name", "sign", status=2)
        moved = self.invoke(
            "move",
            "sign",
            "--asset",
            "panel-lod",
            "--scale",
            "2,3,4",
            "--at",
            "1,2,0",
            "--no-background",
        )["actor"]
        self.assertEqual(moved["asset"], "panel-lod")
        self.assertEqual(moved["at"], [1, 2, 0])
        self.assertEqual(moved["scale"], [2, 3, 4])
        self.assertFalse(moved["background"])
        self.assertEqual(moved["body"], "fixed")
        doc = self.invoke("list")
        self.assertIn(moved, doc["actors"])
        self.assertEqual(doc["assets"]["panel-lod"]["parent"], "panel")
        self.assertEqual(self.invoke("remove", "sign")["actor"], moved)
        self.invoke("remove", "sign", status=2)
        final = self.invoke("list")
        self.assertEqual(final["assets"], doc["assets"])
        self.assertNotIn(moved, final["actors"])
        self.assertEqual(saved, mesh.read_bytes())

    def test_material_override_and_camera(self):
        self.create("--empty")
        Image.new("RGB", (4, 4), "#808080").save(self.root / "metal.png")
        material = self.invoke("material", "metal.png", "--size", "8", "--metallic", ".9")
        self.assertEqual(material["textures"], 1)
        self.invoke("move", "floor", "--material", "metal")
        self.assertEqual(self.invoke("list")["actors"][0]["material"], "metal")
        self.assertNotIn("material", self.invoke("move", "floor", "--material", "-")["actor"])
        self.invoke("camera", "--position", "-1,2,3", "--target", "0,1,-1", "--fov", "50")
        self.assertEqual(
            json.loads(self.manifest.read_text())["camera"],
            {"position": [-1, 2, 3], "target": [0, 1, -1], "fov": 50},
        )

    def test_local_library_duplicate_and_checksum(self):
        self.create("--empty")
        model = self.root / "paint.glb"
        textured_glb(model)
        key = "test-painted-panel"
        args = (
            "library",
            "add",
            key,
            model.name,
            "--license",
            "LicenseRef-Owned",
            "--credit",
            "Toolkit fixture",
        )
        item = self.invoke(*args)["item"]
        self.assertEqual(item["sha256"], hashlib.sha256(model.read_bytes()).hexdigest())
        self.invoke(*args, status=2)
        model.unlink()
        self.assertEqual(self.invoke("library", "search", key)["items"], [dict(item, cached=True)])
        self.assertEqual(self.invoke("library", "use", key, "--size", "8")["name"], key)
        self.invoke("library", "use", key, status=2)
        record = self.invoke("list")["assets"][key]
        self.assertEqual(record["library"], key)
        for field in ("sha256", "license", "credit"):
            self.assertEqual(record[field], item[field])
        (self.root / "library" / key / "model.glb").write_bytes(b"corrupt")
        before = self.manifest.read_bytes()
        invalid = self.invoke("library", "use", key, "--name", "copy", status=2)
        self.assertIn("checksum", invalid["error"].lower())
        self.assertEqual(before, self.manifest.read_bytes())

    def test_bad_arguments_return_json_without_changes(self):
        self.create("--empty")
        before = self.manifest.read_bytes()
        for args in (
            ("bad-command",),
            ("move",),
            ("place", "ghost"),
            ("place", "sphere", "--name", "../outside"),
            ("place", "box", "--at", "0,1"),
            ("move", "floor", "--scale", "1,-1,1"),
            ("move", "floor", "--asset", "missing"),
            ("move", "floor", "--roughness", "nan"),
            ("move", "floor", "--unknown"),
            ("camera", "--position", "0,1,2", "--target", "0,1,2"),
        ):
            with self.subTest(args=args):
                self.invoke(*args, status=2)
                self.assertEqual(before, self.manifest.read_bytes())
        self.manifest.write_text("{")
        self.invoke("list", status=2)
        report = self.invoke("doctor", status=1)
        self.assertFalse(report["passed"])
        self.assertIn(self.manifest.name, " ".join(report["errors"]))

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Requires web build and Chromium"
    )
    def test_build_and_browser(self):
        self.create()
        build = self.invoke("build", "--web")
        html = Path(build["html"])
        self.assertEqual(html, self.root / "dist/index.html")
        self.assertEqual(html.stat().st_size, build["bytes"])
        self.assertGreater(build["wasm_bytes"], 0)
        self.assertNotIn("profiling", build["modules"])
        self.assertNotIn("window.schwartz={engine,scene}", html.read_text())
        view = self.invoke(
            "test",
            "--visual",
            "--update",
            "--width",
            "240",
            "--height",
            "136",
            "--angles",
            "2",
            "--focus",
            "core",
        )
        self.assertTrue(view["approved"])
        repeated = self.invoke("test", "--visual")
        self.assertEqual(len(repeated["comparisons"]), 2)
        self.assertTrue(repeated["passed"])
        self.assertTrue(Path(repeated["gallery"]).is_file())
        play = self.invoke("test", "--width", "240", "--height", "136")
        self.assertTrue(play["passed"])
        self.assertGreater(play["assertions"], 0)
        self.assertTrue(play["steps"][-1]["state"]["won"])
        (self.root / "fail.json").write_text('[{"expect":{"won":true}}]')
        failed = self.invoke(
            "playtest", "--steps", "fail.json", "--width", "240", "--height", "136", status=1
        )
        self.assertFalse(failed["passed"])
        self.assertEqual(failed["steps"][0]["failed"][0]["name"], "won")
        self.invoke("move", "core", "--color", "0,0,1")
        changed = self.invoke("test", "--visual", status=1)
        self.assertTrue(any(not row["passed"] for row in changed["comparisons"]))


if __name__ == "__main__":
    unittest.main()
