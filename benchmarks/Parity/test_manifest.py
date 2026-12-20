"""Run with python3 -m unittest discover -s benchmarks/Parity -p test_manifest.py."""

import json
from pathlib import Path
import tempfile
import unittest

import manifest


class InputFreeze(unittest.TestCase):
    def test_project_stanza_only(self):
        ini = "\n".join([
            "[/Script/Engine.RendererSettings]", "r.RayTracing=True",
            " r.RayTracing = False ; software", "r.ReflectionMethod=1",
            "OutputDir=/private", "Token=private", "r.Shadow.Virtual.Enable=/private",
            "[not a renderer]", "r.RayTracing=True",
        ])
        self.assertEqual(manifest.renderer_config(ini), {"r.RayTracing": 0, "r.ReflectionMethod": 1})

    def test_no_log_data_is_not_an_active_path(self):
        log = manifest.audit_log(manifest.diagnostic_log(""))
        self.assertFalse(log["observations"]["loadedOriginalLevel"])
        self.assertIsNone(log["drawnFeatures"]["nanitePerMesh"])
        self.assertIn("r.Nanite", log["targetDifferences"]["cvars"]["unreported"])

    def test_audit_editor_with_runtime_overrides(self):
        observed = manifest.diagnostic_log("\n".join([
            "LogInit: ExecutableName: UnrealEditor",
            "LogInit: Command Line: /private -ResX=1920 -ResY=1080 -NoTextureStreaming",
            "LogInit: Selected Device Profile: [LinuxEditor]",
            "LogGlobalStatus: LoadMap Load map complete /Game/LS_Mod/MA_Mod03",
            "LogConfig: Applying CVar settings from Section [ShadowQuality@3] File [Scalability]",
            "LogConfig: Set CVar [[r.Shadow.Virtual.Enable:1]]",
            "LogConfig: Set CVar [[r.Nanite.ProjectEnabled:1]]",
            'r.Shadow.Virtual.Enable = "0"',
            't.MaxFPS = "25"',
            "LogVulkanRHI: Warning: The driver does not support acceleration structures in "
            "the mutable descriptor set, ray tracing disabled.",
        ]))
        report = manifest.audit_log(observed)
        self.assertNotIn("/private", json.dumps(report))
        self.assertEqual(report["source"], "editor diagnostic")
        self.assertEqual(observed["requestedOutput"], [1920, 1080])
        self.assertTrue(observed["loadedOriginalLevel"])
        self.assertTrue(observed["driverDisabledRayTracing"])
        self.assertEqual(report["targetDifferences"]["groups"]["different"], {"ShadowQuality": 3})
        self.assertEqual(report["targetDifferences"]["cvars"]["different"],
                         {"r.Shadow.Virtual.Enable": 0, "t.MaxFPS": 25})
        self.assertIn("r.Nanite", report["targetDifferences"]["cvars"]["unreported"])
        self.assertTrue(report["targetDifferences"]["runtime"]["different"]["textureStreamingDisabled"])

    def test_game_smoke_and_cook_are_distinct(self):
        base = "LogInit: ExecutableName: UnrealGame\n"
        log = base + (
            "[2026.12.20-14.30.02:018][  0]LogConfig: Set CVar [[r.Nanite:1]]\n"
            '[2026.12.20-14.30.02:018][  2]r.Nanite = "0" LastSetBy: SystemSettingsIni\n'
            'LogConsoleManager: Display: r.Lumen.HardwareRayTracing = "0" LastSetBy: SystemSettingsIni\n'
            'LogInit: Command Line: -ResX=1280 -ResY=720\n'
        )
        report = manifest.audit_log(manifest.diagnostic_log(log))
        self.assertEqual(report["source"], "standalone UnrealGame log")
        self.assertEqual(report["observations"]["cvarsQueried"],
                         {"r.Nanite": 0, "r.Lumen.HardwareRayTracing": 0})
        self.assertEqual(report["targetDifferences"]["cvars"]["different"], {"r.Nanite": 0})
        self.assertTrue(report["targetDifferences"]["runtime"]["different"]["requestedOutput"])
        cook = "LogInit: ExecutableName: UnrealEditor-Cmd\nLogInit: Command Line: -run=Cook "
        self.assertEqual(manifest.audit_log(manifest.diagnostic_log(cook))["source"], "cook diagnostic")

    def test_map_names_must_match(self):
        wrong = "LogGlobalStatus: LoadMap Load map complete " + manifest.MAP + "_copy"
        self.assertFalse(manifest.diagnostic_log(wrong)["loadedOriginalLevel"])

    def test_inventory_commits_relative_names_and_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            a, b = root / "a.dump", root / "b.dump"
            a.write_bytes(b"b")
            b.write_bytes(b"a")
            old = manifest.inventory(root, [a, b])
            self.assertEqual(old, manifest.inventory(root, [b, a]))
            b.write_bytes(b"z")
            self.assertNotEqual(old["sha256"], manifest.inventory(root, [a, b])["sha256"])
            b.write_bytes(b"a")
            moved = b.rename(root / "c.dump")
            self.assertNotEqual(old["sha256"], manifest.inventory(root, [a, moved])["sha256"])
            chunks = root / (manifest.digest(a) + ".bin")
            chunks.write_bytes(a.read_bytes())
            self.assertEqual(manifest.inventory(root, [chunks], True)["files"], 1)
            chunks.write_bytes(b"c")
            with self.assertRaises(ValueError):
                manifest.inventory(root, [chunks], True)
            alias = root / "alias.dump"
            alias.symlink_to(a)
            with self.assertRaises(ValueError):
                manifest.inventory(root, [alias])

    def test_probe_rejects_bad_frames_and_fallbacks(self):
        report = {"runs": [
            {"requested": api, "actual": api, "quality": 3, "frame": {
                "nonuniform": True, "internal": [1920, 1080], "output": [1920, 1080]}}
            for api in ("webgpu", "webgl2")
        ]}
        self.assertEqual(manifest.browser_issues(report), [])
        gpu, gl = report["runs"]
        gpu.update(actual="webgl2", software=True, errors=["pageerror"])
        gl["frame"].update(nonuniform=False, internal=[960, 540])
        issues = manifest.browser_issues(report)
        self.assertEqual(len(issues), 5)
        self.assertIn("webgpu software fallback", issues)
        self.assertIn("webgl2 unexpected resolution", issues)

    def test_frozen_snapshot(self):
        data = json.loads(Path(__file__).with_name("lower-sector.json").read_text())
        self.assertTrue(data["unreal"]["matchesBuild"])
        self.assertEqual(data["source"]["mapSha256"], manifest.ORIGINAL_MAP)
        self.assertEqual(data["source"]["archiveSha256"], manifest.ORIGINAL_ZIP)
        self.assertEqual(data["source"]["packages"]["files"], 270)
        self.assertEqual(data["target"], manifest.TARGET)
        self.assertEqual(data["unreal"]["log"]["source"], "editor diagnostic")
        self.assertEqual(manifest.browser_issues(data["schwartz"]["probe"]), [])
        self.assertNotIn("/home/", json.dumps(data))


if __name__ == "__main__":
    unittest.main()
