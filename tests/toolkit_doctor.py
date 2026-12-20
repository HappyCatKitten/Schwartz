"""Read-only project validation, including assets the current scene does not use."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.assets import generate_material, import_asset
from tools.agent.doctor import doctor
from tools.agent.packager import scene_id
from tools.agent.project import NAME, digest, new_project, project, read, write


class DoctorTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        new_project(self.root, "Diagnostics")
        self.doc = project(self.root)
        self.scene = self.root / NAME
        probe = patch("tools.agent.doctor._probe", return_value=None)
        probe.start()
        self.addCleanup(probe.stop)

    def check(self, *expected):
        write(self.scene, self.doc)
        report = doctor(self.root)
        json.dumps(report, allow_nan=False)
        self.assertEqual(report["passed"], not expected, report)
        for text in expected:
            self.assertIn(text, " ".join(report["errors"]))
        return report

    def test_optional_tools_are_warnings_and_no_writes(self):
        report = self.check()
        self.assertFalse(report["diagnostics"]["dependencies"]["chromium"])
        self.assertIn("Chromium", " ".join(report["warnings"]))
        self.assertGreater(report["diagnostics"]["scene"]["triangles"], 0)
        self.assertFalse((self.root / ".schwartz").exists())
        self.assertEqual(project(self.root), self.doc)

    def test_invalid_manifest(self):
        for content in ('{"version":', "null", "[]", "{}"):
            self.scene.write_text(content)
            report = doctor(self.root)
            self.assertFalse(report["passed"])
            self.assertIn(NAME, report["errors"][0])

    def test_multiple_actor_errors(self):
        self.doc["actors"].extend(
            [
                dict(name="core", asset="missing", material="broken", at=[0] * 3),
                dict(name="other", asset="box", scale=[-1] * 3, at=[0] * 3),
                None,
            ]
        )
        self.check(
            "duplicate actor",
            "missing asset missing",
            "missing material broken",
            "scale",
            "Expected an actor object",
        )

    def test_bad_camera_and_lighting(self):
        self.doc["camera"] = dict(position=[1] * 3, target=[1] * 3)
        self.check("Camera position")
        self.doc["lighting"]["elevation"] = 91
        self.check("elevation")

    def test_unplaced_asset(self):
        obj = self.root / "panel.obj"
        obj.write_text("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")
        dest = self.root / "assets/panel"
        dest.mkdir(parents=True)
        import_asset(obj, dest, size=16)
        self.doc["assets"]["panel"] = dict(source=obj.name, sha256=digest(obj))
        obj.unlink()  # The cooked asset must be usable without the source.
        self.check()
        mesh = dest / "mesh0.npz"
        mesh.write_bytes(b"corrupt")
        self.check("assets/panel")
        mesh.unlink()
        self.check("mesh0.npz")

    def test_unplaced_material(self):
        image = self.root / "granite.png"
        Image.new("RGB", (16, 16), "#303030").save(image)
        dest = self.root / "materials/granite"
        dest.mkdir(parents=True)
        generate_material(image, dest, size=16)
        self.doc["materials"]["granite"] = dict(source=image.name, sha256=digest(image))
        self.check()
        (dest / "a0.webp").unlink()
        self.check("a0.webp")
        info = read(dest / "material.json")
        info["materials"][0][5] = 4
        write(dest / "material.json", info)
        self.check("Invalid roughness")

    def test_lod_dependencies_and_records(self):
        self.doc["assets"].update(
            a=dict(parent="b"),
            b=dict(parent="a"),
            c=dict(parent="unknown", source="c.obj", sha256="bad"),
        )
        self.check("LOD parent cycle", "missing LOD parent", "Invalid source sha256")

    def test_stale_and_incomplete_bakes(self):
        bake = self.root / ".schwartz/bake/bake.json"
        write(bake, dict(scene="old"))
        report = self.check()
        self.assertIn("Stale lighting", " ".join(report["warnings"]))
        self.assertEqual(report["diagnostics"]["lighting"], "stale")
        write(bake, dict(scene=scene_id(self.root, self.doc)))
        self.check("stage.scw")


if __name__ == "__main__":
    unittest.main()
