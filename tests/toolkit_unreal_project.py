"""Read-only Unreal scan and mocked commandlet tests. No editor or Unreal assets needed."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent import unreal_project as ue


class UnrealProjectTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.source = self.root / "Test Project" / "Example.uproject"
        self.dest = self.root / "Export Data"
        self.maps = self.source.parent / "Content" / "Maps"
        self.maps.mkdir(parents=True)
        for filename in ("Yard.umap", "Garage.umap", "Door.uasset", "unused.png"):
            (self.maps / filename).write_bytes(b"fixture")
        self.config = self.source.parent / "Config" / "DefaultEngine.ini"
        self.config.parent.mkdir()
        self.config.write_text(
            "[/Script/EngineSettings.GameMapsSettings]\n"
            "EditorStartupMap=/Game/Maps/Garage.Garage\n"
            "GameDefaultMap=World'/Game/Maps/Yard.Yard'\n",
            encoding="utf-8-sig",
        )
        self.description = dict(
            FileVersion=3,
            EngineAssociation="5.6",
            Modules=[dict(Name="Drive", AdditionalDependencies=["Engine"])],
            Plugins=[
                dict(Name="GLTFExporter", Enabled=True),
                dict(Name="PythonScriptPlugin", Enabled=False),
            ],
        )
        self.source.write_text(json.dumps(self.description), encoding="utf-8-sig")
        self.script = self.root / "unreal_export.py"
        self.script.write_text("# Fixture")
        # No executable is ever invoked. Only check the host's subprocess request.
        self.run = self.enterContext(patch.object(ue.subprocess, "run"))
        self.enterContext(patch.object(ue, "SCRIPT", self.script))
        self.enterContext(patch.dict(os.environ, {"UE_EDITOR": sys.executable}))

    def test_ocean_stages_only_content(self):
        (self.maps / "L_Dev_Ocean.umap").write_bytes(b"map")
        (self.maps / "Payload.m.ubulk").write_bytes(b"bulk")
        (self.maps / "init_unreal.py").write_text("raise RuntimeError")
        (self.maps / "Unrelated.uasset").symlink_to(self.source)
        marker = self.source.read_bytes()
        opened = []

        def export(editor, source, level, target, **flags):
            self.assertNotEqual(source, self.source)
            self.assertEqual(level, "/Game/Maps/L_Dev_Ocean")
            self.assertEqual(flags, dict(landscapes=True, ocean_research=True, original_project=self.source))
            self.assertNotIn("Modules", json.loads(source.read_text()))
            content = source.parent / "Content" / "Maps"
            self.assertEqual((content / "Payload.m.ubulk").read_bytes(), b"bulk")
            self.assertEqual((content / "L_Dev_Ocean.umap").read_bytes(), b"map")
            self.assertFalse((content / "init_unreal.py").exists())
            self.assertFalse((content / "Unrelated.uasset").exists())
            opened.append(source)
            (target / "scene.json").write_text(json.dumps(dict(
                version=1, actors=[], source=dict(map=level)
            )))

        with patch.object(ue, "_run_editor", side_effect=export):
            result = ue.export_project(self.source, None, self.dest, ocean_research=True)
        self.assertEqual(result["map"], "/Game/Maps/L_Dev_Ocean")
        self.assertFalse(opened[0].exists())
        self.assertEqual(self.source.read_bytes(), marker)
        self.run.assert_not_called()

    def test_scan(self):
        info = ue.scan(self.source)
        json.dumps(info, allow_nan=False)
        self.run.assert_not_called()
        self.assertEqual(info["maps"], ["/Game/Maps/Garage", "/Game/Maps/Yard"])
        self.assertEqual(info["map_count"], 2)
        self.assertEqual(info["assets"], 1)
        self.assertEqual(info["name"], "Example")
        self.assertEqual(info["engine"], "5.6")
        self.assertEqual(info["default_map"], "/Game/Maps/Yard")
        self.assertEqual(info["editor_startup_map"], "/Game/Maps/Garage")
        self.assertEqual(info["modules"], ["Drive"])
        self.assertEqual(info["dependencies"]["modules"], ["Engine"])
        self.assertTrue(info["has_code"])
        self.assertEqual(info["plugins"], ["GLTFExporter"])
        self.assertIn("PythonScriptPlugin", " ".join(info["warnings"]))
        self.assertFalse(self.dest.exists())

    def test_select_map(self):
        self.config.write_text(
            "[/Script/EngineSettings.GameMapsSettings]\n"
            "GameDefaultMap=/Game/Missing\n+Unused=X\n+Unused=Y\n"
            'EditorStartupMap="/Game/Maps/Garage.Garage" ; startup\n'
            "[Other]\nGameDefaultMap=/Game/Maps/Yard\n",
            encoding="utf-16",
        )
        self.assertEqual(ue.scan(self.source)["default_map"], "/Game/Maps/Garage")
        self.config.unlink()
        self.assertIsNone(ue.scan(self.source)["default_map"])
        for level in (None, "/Engine/Foo", "/Game/Fake", "/Game/../Other", "-run=anything"):
            with self.assertRaisesRegex(ValueError, "existing /Game map"):
                ue.export_project(self.source, level, self.dest)
        (self.maps / "Yard.umap").unlink()
        self.assertEqual(ue.scan(self.source)["default_map"], "/Game/Maps/Garage")
        (self.maps / "Garage.umap").unlink()
        self.assertIn("No unpacked", " ".join(ue.scan(self.source)["warnings"]))
        self.run.assert_not_called()

    def test_bad_descriptor(self):
        for text in ("{", "[]", '{"Modules": [1]}', '{"Plugins": {}}'):
            self.source.write_text(text)
            with self.assertRaises(ValueError):
                ue.scan(self.source)
        with self.assertRaisesRegex(ValueError, ".uproject"):
            ue.scan(self.maps / "Garage.umap")

    def test_ignores_descriptor_executable_and_local_binaries(self):
        fake = self.source.parent / "UnrealEditor-Cmd"
        fake.write_text("not an editor")
        fake.chmod(0o755)
        self.source.write_text(json.dumps(dict(EngineAssociation=str(fake), UE_EDITOR=str(fake))))
        for value in ("", "UnrealEditor-Cmd", str(fake)):
            with patch.dict(os.environ, {"UE_EDITOR": value, "PATH": str(fake.parent)}):
                with self.assertRaisesRegex(ValueError, "UE_EDITOR"):
                    ue.export_project(self.source, None, self.dest)
        self.run.assert_not_called()

    def test_export_arguments_and_source_preservation(self):
        original = {f: f.read_bytes() for f in self.source.parent.rglob("*") if f.is_file()}

        def mock_editor(cmd, **kwargs):
            self.assertEqual(cmd[:2], [str(Path(sys.executable).resolve()), str(self.source)])
            self.assertIn("-run=pythonscript", cmd)
            self.assertIn(f"-script={self.script}", cmd)
            self.assertIn("-EnablePlugins=" + ",".join(ue.PLUGINS), cmd)
            self.assertIn("-unattended", cmd)
            self.assertFalse(kwargs.get("shell"))
            self.assertFalse(Path(kwargs["cwd"]).is_relative_to(self.source.parent))
            self.assertGreater(kwargs["timeout"], 0)
            env = kwargs["env"]
            self.assertEqual(env["SCHWARTZ_MAP"], "/Game/Maps/Garage")
            self.assertEqual(env["SCHWARTZ_EXPORT"], str(self.dest))
            self.assertNotIn("PYTHONPATH", env)
            (self.dest / "scene.json").write_text(
                json.dumps(dict(version=1, source=dict(map=env["SCHWARTZ_MAP"]), actors=[]))
            )
            return subprocess.CompletedProcess(cmd, 0)

        self.run.side_effect = mock_editor
        info = ue.export_project(self.source, "/Game/Maps/Garage", self.dest)
        self.assertEqual(info["map"], "/Game/Maps/Garage")
        self.assertEqual(info["scene"], str(self.dest / "scene.json"))
        self.assertEqual(
            original, {f: f.read_bytes() for f in self.source.parent.rglob("*") if f.is_file()}
        )
        self.run.assert_called_once()

    def test_protect_source_and_previous_export(self):
        self.dest.mkdir()
        scene = self.dest / "scene.json"
        scene.write_text("keep")
        for path in (self.source.parent / "out", self.dest):
            with self.assertRaises(ValueError):
                ue.export_project(self.source, None, path)
        self.run.assert_not_called()
        self.assertEqual(scene.read_text(), "keep")

    def test_failures_are_actionable(self):
        def failed(cmd, **kwargs):
            kwargs["stdout"].write(b"Error: PythonScriptCommandlet not found\n")
            return subprocess.CompletedProcess(cmd, 1)

        self.run.side_effect = failed
        with self.assertRaisesRegex(
            RuntimeError, r"(?s)PythonScriptPlugin.*PythonScriptCommandlet"
        ):
            ue.export_project(self.source, None, self.dest)
        self.run.side_effect = subprocess.TimeoutExpired("UnrealEditor-Cmd", 1800)
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            ue.export_project(self.source, None, self.dest)
        self.run.side_effect = None
        self.run.return_value = subprocess.CompletedProcess([], 0)
        with self.assertRaisesRegex(RuntimeError, "missing scene.json"):
            ue.export_project(self.source, None, self.dest)

    def test_reject_invalid_scene(self):
        def malformed(cmd, **kwargs):
            (self.dest / "scene.json").write_text("truncated")
            return subprocess.CompletedProcess(cmd, 0)

        self.run.side_effect = malformed
        with self.assertRaisesRegex(ValueError, "invalid scene.json"):
            ue.export_project(self.source, None, self.dest)

    def test_reject_unexpected_map(self):
        def wrong_map(cmd, **kwargs):
            (self.dest / "scene.json").write_text(
                json.dumps(dict(version=1, source=dict(map="/Game/Maps/Other"), actors=[]))
            )
            return subprocess.CompletedProcess(cmd, 0)

        self.run.side_effect = wrong_map
        with self.assertRaisesRegex(ValueError, "different map"):
            ue.export_project(self.source, None, self.dest)


if __name__ == "__main__":
    unittest.main()
