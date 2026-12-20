"""Offline checks for the Linux reference recipe. No installed engine needed."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import ue_cook as u


class Reference(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.e, self.s, self.w = (base / name for name in ("Engine", "input", "sandbox"))
        self.level = self.s / u.MAP_FILE
        u.write(self.level, "map fixture")
        u.write(self.s / "Content/LS_Mod/model.uasset", "model fixture")
        u.write(self.s / "Content/LS_Mod/skip.py", "non-package")
        u.write(self.s / "Plugins/skip.uplugin", "plugin")
        version = dict(MajorVersion=5, MinorVersion=9, PatchVersion=0, Changelist=1)
        u.write(self.e / "Build/Build.version", version)
        binary = self.e / "Binaries/Linux"
        self.runtime = binary / "UnrealGame"
        for name in ("UnrealGame", "UnrealEditor-Cmd", "ShaderCompileWorker"):
            u.write(binary / name, "dummy")
            (binary / name).chmod(0o700)
        u.write(binary / "UnrealGame.target", {
            "Configuration": "Development", "Version": version, "Platform": "Linux",
            "RuntimeDependencies": [{"Type": "UFS", "Path": "$(EngineDir)/extra.txt"}],
        })
        u.write(self.e / "extra.txt", "runtime data")
        u.write(self.e / "Config/Base.ini", "[empty]")
        flag = patch.object(u, "MAP_SHA", u.sha(self.level))
        flag.start()
        self.addCleanup(flag.stop)
        self.args = (self.e, self.w, self.s)

    def test_check_does_not_stage(self):
        u.prepare(*self.args, False)
        self.assertFalse(self.w.exists())
        u.write(self.level, "changed")
        with self.assertRaisesRegex(ValueError, "map digest"):
            u.prepare(*self.args, True)

    def test_skip_code_reject_symlink_and_existing_root(self):
        link = self.s / "Content/LS_Mod/linked.uasset"
        link.symlink_to(self.level)
        with self.assertRaisesRegex(ValueError, "linked content"):
            u.prepare(*self.args, True)
        link.unlink()
        u.prepare(*self.args, True)
        self.assertEqual(len(list((self.w / u.NAME / "Content/LS_Mod").iterdir())), 2)
        self.assertFalse((self.w / u.NAME / "Plugins").exists())
        self.assertFalse(self.level.samefile(self.w / u.NAME / u.MAP_FILE))
        with self.assertRaisesRegex(ValueError, "empty scratch"):
            u.prepare(*self.args, True)

    def test_only_cooked_data_enters_stage(self):
        u.prepare(*self.args, True)
        with self.assertRaisesRegex(ValueError, "successful Linux cook"):
            u.stage(self.e, self.w)
        cooked = self.w / u.NAME / "Saved/Cooked/Linux" / u.NAME
        u.write(cooked / "AssetRegistry.bin", "registry")
        u.write(cooked / u.MAP_FILE, "cooked map")
        u.stage(self.e, self.w)
        game = self.w / "stage"
        self.assertTrue(self.runtime.samefile(game / "Engine/Binaries/Linux/UnrealGame"))
        self.assertEqual((game / u.NAME / u.MAP_FILE).read_text(), "cooked map")
        self.assertFalse((game / u.NAME / "Content/LS_Mod/model.uasset").exists())
        self.assertTrue((game / "Engine/extra.txt").is_symlink())
        self.assertIn("SF_VULKAN_SM6", (game / u.NAME / "Config/DefaultEngine.ini").read_text())


if __name__ == "__main__":
    unittest.main()
