"""Exercise multi-map conversion offline, including the actual CLI and HTML reports."""

import errno
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import cli, packager, unreal_batch, unreal_project
from tools.agent.project import read, write

FIRST = "/Game/East/Start"
DEFAULT = "/Game/West/Start"
SCRIPT = "</script><script>window.bad = true</script>"


class BatchTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.project = self.root / "Game" / "Race.uproject"
        self.dest = self.root / "Web"
        self.config = self.project.parent / "Config/DefaultEngine.ini"
        write(self.project, {"FileVersion": 3, "Modules": [{"Name": "Race"}]})
        write(
            self.config,
            "[/Script/EngineSettings.GameMapsSettings]\n"
            f"GameDefaultMap={DEFAULT}.Start\nEditorStartupMap={FIRST}\n",
        )
        for level in (FIRST, DEFAULT):
            self.map_file(level)
        self.failures = {}
        self.scan = self.enter(
            patch.object(unreal_project, "scan", wraps=unreal_project.scan)
        )
        self.editor = self.enter(
            patch.object(unreal_project, "_run_editor", side_effect=self.export)
        )
        self.build = self.enter(
            patch.object(packager, "build", side_effect=self.compile_page)
        )
        self.open = self.enter(
            patch.object(unreal_batch.webbrowser, "open", return_value=True)
        )
        self.enter(
            patch.dict(
                os.environ, {"UE_EDITOR": sys.executable, "SCHWARTZ_MCP_UE": "0"}
            )
        )

    def enter(self, context):
        value = context.start()
        self.addCleanup(context.stop)
        return value

    def map_file(self, level):
        path = (
            self.project.parent / "Content" / (level.removeprefix("/Game/") + ".umap")
        )
        write(path, b"placeholder used by the mock editor")
        return path

    def export(self, editor, source, level, dest, **_):
        if level in self.failures:
            raise self.failures[level]
        # Three particles supply actual cookable geometry without external files.
        write(
            dest / "scene.json",
            {
                "version": 1,
                "source": {
                    "map": level,
                    "project": source.name,
                    "engine": "5.9",
                    "units": "cm",
                    "up": "Z",
                },
                "actors": [],
                "meshes": {},
                "cloth": [
                    {
                        "name": "Flag",
                        "positions": [[0, 0, 100], [100, 0, 100], [0, 0, 0]],
                        "indices": [0, 1, 2],
                        "pins": [0, 1],
                    }
                ],
                "startup": {"source": "map", "status": "no_default_pawn"},
                "skipped": {"Unmodelled component": 1} if level == FIRST else {},
                "warnings": ["Review the imported fabric."],
            },
        )

    @staticmethod
    def compile_page(folder):
        # Distinguish same-name maps in separate /Game folders.
        page = folder / "dist/index.html"
        level = read(folder / "schwartz.json")["unreal"]["level"]
        write(page, "<html>" + level + "</html>")
        return {"bytes": page.stat().st_size, "html": str(page)}

    def convert(self, *args, source=None, sandbox=None):
        parser, _ = cli.command_tree()
        options = parser.parse_args(
            [
                "unreal",
                "convert",
                str(source or self.project),
                "--all-maps",
                "--out",
                str(self.dest),
                *args,
            ]
        )
        return cli.run(self.root, options, sandbox)

    def test_selected_project_default_and_level_isolation(self):
        result = self.convert("--open")
        self.scan.assert_called_once_with(self.project)
        self.assertEqual(result["requested_map"], DEFAULT)
        self.assertEqual(result["entry_map"], DEFAULT)
        self.assertTrue(result["built"])
        self.assertEqual((result["converted"], result["failed"]), (2, 0))
        self.assertEqual([item["map"] for item in result["maps"]], [DEFAULT, FIRST])
        self.assertEqual(len({item["id"] for item in result["maps"]}), 2)
        launcher = Path(result["html"])
        self.open.assert_called_once_with(launcher.as_uri())
        self.assertEqual(self.build.call_count, 2)
        self.assertEqual(read(Path(result["report"]))["maps"], result["maps"])
        report = Path(result["gallery"]).read_text()
        self.assertIn("Partial", report)
        for item in result["maps"]:
            detail = read(self.dest / item["report"])
            self.assertEqual(item["startup"], detail["startup"])
            self.assertEqual(item["stats"], detail["stats"])
            self.assertEqual(item["warning_count"], len(detail["warnings"]))
            self.assertIn("#" + item["id"], report)
            self.assertIn(item["map"], (self.dest / item["html"]).read_text())

    def test_explicit_map_and_content_only_options_reach_each_editor(self):
        result = self.convert(
            "--map",
            FIRST + ".Start",
            "--content-only",
            "--physics-bridges",
            "--landscapes",
            "--region-cm=-5,-10,-15,100,200,300",
        )
        self.assertEqual(result["entry_map"], FIRST)
        self.assertEqual(
            [c.args[2] for c in self.editor.call_args_list], [FIRST, DEFAULT]
        )
        for call in self.editor.call_args_list:
            self.assertEqual(call.kwargs["original_project"], self.project)
            self.assertNotEqual(call.args[1], self.project)
            self.assertTrue(call.kwargs["physics_bridges"])
            self.assertTrue(call.kwargs["landscapes"])
            self.assertEqual(call.kwargs["region_cm"], [-5, -10, -15, 100, 200, 300])
            self.assertFalse(call.args[1].exists(), "temporary staged project leaked")
        self.scan.assert_called_once()

    def test_existing_destination_created_mid_import_is_never_overwritten(self):
        def concurrent_build(folder):
            write(self.dest / "owner.txt", "existing")
            return self.compile_page(folder)

        self.build.side_effect = concurrent_build
        with self.assertRaisesRegex(ValueError, "during conversion"):
            self.convert("--open")
        self.assertEqual(list(self.dest.iterdir()), [self.dest / "owner.txt"])
        self.assertEqual((self.dest / "owner.txt").read_text(), "existing")
        self.open.assert_not_called()

    def test_blocked_browser_preserves_launcher_and_reports(self):
        self.open.side_effect = OSError("no desktop")
        result = self.convert("--open")
        self.assertFalse(result["opened"])
        self.assertTrue(any("manually" in message for message in result["warnings"]))
        self.assertTrue(Path(result["html"]).is_file())
        self.assertTrue(Path(result["report"]).is_file())

    def test_bad_entry_falls_back_to_first_working_map_and_escapes_errors(self):
        self.failures[DEFAULT] = RuntimeError(SCRIPT)
        result = self.convert()
        self.assertEqual(
            (result["requested_map"], result["entry_map"]), (DEFAULT, FIRST)
        )
        self.assertEqual((result["converted"], result["failed"]), (1, 1))
        bad, good = result["maps"]
        self.assertEqual(bad["error"], SCRIPT)
        self.assertNotIn("html", bad)
        self.assertFalse((self.dest / "levels" / bad["id"]).exists())
        self.assertTrue((self.dest / good["html"]).is_file())
        gallery = Path(result["gallery"]).read_text()
        self.assertNotIn(SCRIPT, gallery)
        self.assertIn("&lt;/script&gt;", gallery)
        launch = Path(result["html"]).read_text()
        self.assertNotIn(DEFAULT, launch)
        self.assertIn(FIRST, launch)
        self.assertTrue(any(DEFAULT in w for w in result["warnings"]))

    def test_ordinary_failure_between_two_successes_and_no_build(self):
        last = "/Game/Zones/Final"
        self.map_file(last)
        self.failures[FIRST] = subprocess.TimeoutExpired("editor", 60)
        result = self.convert("--no-build")
        self.assertEqual(result["entry_map"], DEFAULT)
        self.assertEqual((result["converted"], result["failed"]), (2, 1))
        self.assertFalse(result["built"])
        self.assertNotIn("html", result)
        self.assertFalse((self.dest / "dist").exists())
        self.assertNotIn(">Play<", Path(result["gallery"]).read_text())
        self.assertEqual(result["maps"][2]["map"], last)
        self.assertTrue((self.dest / result["maps"][2]["report"]).is_file())
        self.build.assert_not_called()
        self.open.assert_not_called()

    def test_storage_failure_does_not_publish_incomplete_project(self):
        self.failures[FIRST] = OSError(errno.ENOSPC, "disk full")
        with self.assertRaises(OSError) as exc:
            self.convert("--open")
        self.assertEqual(exc.exception.errno, errno.ENOSPC)
        self.assertFalse(self.dest.exists())
        self.open.assert_not_called()

    def test_missing_and_malformed_exports_do_not_block_later_maps(self):
        last = "/Game/Zones/Final"
        self.map_file(last)

        def malformed(editor, source, level, dest, **flags):
            if level == FIRST:
                return  # Editor exited without producing a manifest.
            self.export(editor, source, level, dest, **flags)
            if level == DEFAULT:
                manifest = read(dest / "scene.json")
                manifest["actors"] = [{"cls": "StaticMeshActor", "mesh": "unknown"}]
                write(dest / "scene.json", manifest)

        self.editor.side_effect = malformed
        result = self.convert("--no-build")
        self.assertEqual((result["converted"], result["failed"]), (1, 2))
        bad, missing, good = result["maps"]
        self.assertIn("name", bad["error"])
        self.assertIn("scene.json", missing["error"])
        self.assertEqual(result["entry_map"], last)
        self.assertTrue((self.dest / good["report"]).is_file())

    def test_rejects_mismatched_map_manifest_and_keeps_other_results(self):
        def mismatched(editor, source, level, dest, **flags):
            self.export(editor, source, FIRST, dest, **flags)

        self.editor.side_effect = mismatched
        result = self.convert("--no-build")
        self.assertEqual((result["converted"], result["failed"]), (1, 1))
        self.assertIn("different map", result["maps"][0]["error"])
        self.assertEqual(result["entry_map"], FIRST)

    def test_all_failed_keeps_diagnostics_without_launching(self):
        self.failures = {
            FIRST: RuntimeError("Broken map"),
            DEFAULT: ValueError("Invalid metadata"),
        }
        with self.assertRaisesRegex(ValueError, "No map converted"):
            self.convert("--open")
        report = read(self.dest / "conversion/report.json")
        self.assertEqual(report["failed"], 2)
        self.assertIsNone(report["entry_map"])
        self.assertEqual(
            [m["error"] for m in report["maps"]], ["Invalid metadata", "Broken map"]
        )
        self.assertFalse((self.dest / "dist").exists())
        self.open.assert_not_called()

    def test_no_startup_setting_chooses_sorted_first_level(self):
        self.config.unlink()
        self.assertEqual(self.convert("--no-build")["entry_map"], FIRST)

    def test_script_strings_are_data_in_the_launcher(self):
        rows = [{"id": "level-0001", "level": "/Game/%TITLE%" + SCRIPT + "\\雪"}]
        page = unreal_batch._page("unreal_levels.html", "%LEVELS%" + SCRIPT, rows)
        self.assertIn("<title>%LEVELS%&lt;", page)
        self.assertNotIn(SCRIPT, page)
        self.assertEqual(page.count("</script>"), 1)
        payload = page.split("const maps=", 1)[1]
        self.assertEqual(json.JSONDecoder().raw_decode(payload)[0], rows)
        self.assertIn('sandbox","allow-scripts"', page)

    def test_invalid_requests_never_launch_editor(self):
        for args in (
            ("--map", "/Game/NotThere"),
            ("--camera", "Shot"),
            ("--ocean-research",),
            ("--open", "--no-build"),
        ):
            with self.subTest(args=args), self.assertRaises(ValueError):
                self.convert(*args)
        manifest = self.root / "scene.json"
        write(manifest, {"version": 1})
        with self.assertRaisesRegex(ValueError, ".uproject"):
            self.convert(source=manifest)
        with self.assertRaisesRegex(ValueError, "SCHWARTZ_MCP_UE"):
            self.convert(sandbox=self.root)
        with self.assertRaisesRegex(ValueError, "--open"):
            self.convert("--open", sandbox=self.root)
        self.editor.assert_not_called()
        self.assertFalse(self.dest.exists())

    def test_block_missing_editor_and_empty_content(self):
        with (
            patch.dict(os.environ, UE_EDITOR="relative/bin"),
            self.assertRaisesRegex(ValueError, "UE_EDITOR"),
        ):
            self.convert()
        for path in self.project.parent.rglob("*.umap"):
            path.unlink()
        with self.assertRaisesRegex(ValueError, "No unpacked"):
            self.convert()
        self.editor.assert_not_called()


if __name__ == "__main__":
    unittest.main()
