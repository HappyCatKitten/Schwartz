"""Protect hand-authored files when refreshing reports, baselines and builds."""

from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent import checks, packager
from tools.agent.project import new_project, project, read, write


class ProtectionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        new_project(self.root, "Safety")
        self.output = self.root / "results"
        self.baseline = self.root / "baselines/default"
        self.opts = SimpleNamespace(
            command="test",
            out="results",
            visual=True,
            update=True,
            baseline="default",
            tolerance=10,
            max_change=0.01,
        )

    def publish(self, target, marker, filename):
        with tempfile.TemporaryDirectory() as temp:
            stage = Path(temp) / "stage"
            write(stage / marker, {})
            write(stage / filename, "generated")
            checks.install(stage, target, marker)

    def test_concurrent_writers(self):
        from tools.agent.cli import project_lock

        opt = SimpleNamespace(command="build")
        with project_lock(self.root, opt):
            with self.assertRaisesRegex(RuntimeError, "busy"):
                with project_lock(self.root, opt):
                    self.fail("A concurrent writer acquired the lock")
        with project_lock(self.root, opt):
            pass

    def test_require_provenance(self):
        for folder, marker in ((self.output, "report.json"), (self.baseline, "baseline.json")):
            write(folder / marker, {"title": "handmade"})
            with self.assertRaisesRegex(ValueError, "unrelated"):
                self.publish(folder, marker, "new.png")
            self.assertEqual(read(folder / marker), {"title": "handmade"})

    def test_refresh_and_protect_extra_files(self):
        for folder, marker in ((self.output, "report.json"), (self.baseline, "baseline.json")):
            self.publish(folder, marker, "first.png")
            self.publish(folder, marker, "second.png")
            self.assertFalse((folder / "first.png").exists())
            write(folder / "notes.md", "keep me")
            with self.assertRaisesRegex(ValueError, "notes.md"):
                self.publish(folder, marker, "third.png")
            self.assertEqual((folder / "notes.md").read_text(), "keep me")
            self.assertTrue((folder / "second.png").is_file())

    def test_protect_baseline_before_rendering(self):
        self.publish(self.baseline, "baseline.json", "old.png")
        write(self.output / "report.json", {})
        with patch.object(checks, "build") as build:
            with self.assertRaisesRegex(ValueError, "unrelated"):
                checks.browser(self.root, self.opts)
            build.assert_not_called()
        self.assertTrue((self.baseline / "old.png").exists())

    def test_restored_options_cannot_redirect_runner(self):
        self.opts.update = False
        for key in ("html", "mode", "output", "steps", "path"):
            write(self.baseline / "baseline.json", dict(options={key: "bad"}))
            with patch.object(checks, "build") as build:
                with self.assertRaisesRegex(ValueError, "render options"):
                    checks.browser(self.root, self.opts)
                build.assert_not_called()

    def test_handwritten_web_and_agent_pages_survive(self):
        for folder in ("dist", ".schwartz"):
            html = self.root / folder / "index.html"
            write(html, "<!doctype html>\n<title>My game</title>")
            with self.assertRaisesRegex(ValueError, "unrelated"):
                packager.build(self.root, agent=folder == ".schwartz")
            self.assertIn("My game", html.read_text())

    def test_generated_pages_refresh(self):
        source = self.root / "input"
        write(source / "sdk.mjs", "// sample")
        write(source / "pack.json", dict(layers=[], lightmaps=[], images=[]))
        write(source / "scene.json", dict(title="Safety", camera=[], target=[]))
        for folder in ("dist", ".schwartz"):
            html = self.root / folder / "index.html"
            for _ in range(2):
                packager.bundle(source, html, source / "sdk.mjs", folder == ".schwartz")
            self.assertTrue(html.read_bytes().startswith(packager.PLAYER_HEADER))

    def test_missing_and_truncated_probe(self):
        bake = self.root / ".schwartz/bake"
        write(
            bake / "bake.json",
            dict(
                scene=packager.scene_id(self.root, project(self.root)),
                results=dict(reflection=dict(bytes=836400)),
            ),
        )
        for _ in range(2):
            with patch.object(packager, "compile_game") as compile_game:
                with self.assertRaisesRegex(ValueError, "reflection.scre"):
                    packager.build(self.root)
                compile_game.assert_not_called()
            write(bake / "reflection.scre", b"SCRE")


if __name__ == "__main__":
    unittest.main()
