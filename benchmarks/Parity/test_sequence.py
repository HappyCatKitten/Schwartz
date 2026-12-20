"""Camera conversion, sequence inputs and profiling separation without engine binaries."""
import argparse
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import make_sequences as author
import play_sequence as player
import ue_cook


class TestSequencer(unittest.TestCase):
    def test_projection(self):
        for name, cut, start, stop in (("street", 720, 431, 589), ("bridge", 600, 734, 920)):
            spec = author.track(name)
            frames = spec["frames"]
            self.assertEqual(len(frames), 1200)
            self.assertEqual([i for i, row in enumerate(frames) if row["cut"]], [0, cut])
            self.assertEqual([i for i, row in enumerate(frames) if row["cd"]], list(range(start, stop)))
            self.assertTrue(all(abs(v["pose"][-1]-87.467567) < 1e-5 for v in frames))
            self.assertAlmostEqual(spec["lamp"][0], -1043)
            self.assertAlmostEqual(spec["lamp"][1], -595)
            self.assertEqual(spec["lamp"][2], 88)
        p = author.track("street")["frames"][0]["pose"]
        for v, target in zip(p, (-1748.26990, -2114.46175, 70.01848, 0, 15.2, 59)):
            self.assertAlmostEqual(v, target, places=4)

    def test_commands(self):
        for name in author.NAMES:
            args = player.plan(name, "verify", 2, False)
            self.assertTrue(args[0].endswith(name.title()+"?SpectatorOnly=1"))
            self.assertIn("-FixedSeed", args)
            self.assertIn("-UseFixedTimeStep", args)
            self.assertIn("-fps=60", args)
            self.assertNotIn("-NoTextureStreaming", args)
            commands = next(x for x in args if x.startswith("-csvExecCmds=")).split("=", 1)[1]
            poses = [x for x in commands.split(",") if x.endswith(player.POSE)]
            self.assertEqual(len(poses), 48)
            self.assertEqual(poses[0], f"{author.LEAD+2}:{player.POSE}")
            self.assertEqual(poses[-1], f"{author.LEAD+1201}:{player.POSE}")
            args = player.plan(name, "timed", 0, True)
            self.assertIn("-NoTextureStreaming", args)
            self.assertFalse(any("getall" in x or "shot" in x for x in args))
            self.assertNotIn("-csvExecCmds", " ".join(args))
            with self.assertRaises(ValueError):
                player.plan(name, "timed", 0, True, [30])

    def test_route_staging(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            opt = argparse.Namespace(routes=True, cores=4, iterate=True, timeout=1)
            with patch.object(ue_cook, "run") as run:
                with self.assertRaisesRegex(ValueError, "make_sequences"):
                    ue_cook.cook(root, root, opt)
                run.assert_not_called()
                parity = root/ue_cook.NAME/"Content/Parity"
                parity.mkdir(parents=True)
                for name in author.NAMES:
                    for suffix in (".umap", "Run.uasset"):
                        (parity/(name.title()+suffix)).touch()
                with self.assertRaisesRegex(ValueError, "cooked map"):
                    ue_cook.cook(root, root, opt)
                calls = run.call_args.args[2]
                self.assertIn("-iterate", calls)
                self.assertIn("-map="+ue_cook.LEVEL+"+/Game/Parity/Street+/Game/Parity/Bridge", calls)

    def test_no_overwrites(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            with self.assertRaisesRegex(ValueError, "fresh"):
                author.generate(root/"input", root)
            with self.assertRaisesRegex(ValueError, "source project"):
                author.generate(root, root/"Content/Parity")
            with self.assertRaisesRegex(ValueError, "Stage both routes"):
                player.replay(root, "street", "new", "timed", 1, False, [], 2)


if __name__ == "__main__":
    unittest.main()
