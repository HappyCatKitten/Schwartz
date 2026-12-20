"""Fixture tests for the offscreen editor capture, without starting an editor."""
import unittest

import ue_buffers as buffers


def log(stable=False):
    settings = buffers.CVARS | {"r.TextureStreaming": 0}
    if stable:
        settings["r.AntiAliasingMethod"] = 0
    return "\n".join([
        "LogInit: ExecutableName: UnrealEditor",
        "LogInit: Build Configuration: Development",
        "LogInit: Command Line: -game -ResX=1920 -ResY=1080 -NoTextureStreaming",
        "LogGlobalStatus: LoadMap Load map complete /Game/LS_Mod/MA_Mod03",
        'LogCsvProfiler: Display: Metadata set : shaderplatform="VULKAN_SM6"',
        *[f'sg.{name} = "{value}"' for name, value in buffers.TARGET["groups"].items()],
        *[f'{name} = "{value}"' for name, value in settings.items()],
        f'r.BufferVisualizationOverviewTargets = "{",".join(buffers.TARGETS)}"',
        'r.BufferVisualizationDumpFramesAsHDR = "1"',
        'r.BufferVisualizationDumpFrames = "1"',
    ])


class MaterialCapture(unittest.TestCase):
    def test_matched_profile_is_distinct_from_unjittered(self):
        for stable in (False, True):
            profile = buffers.validate_settings(log(stable), stable)
            self.assertTrue(profile["editor"])
            with self.assertRaisesRegex(ValueError, "AntiAliasingMethod"):
                buffers.validate_settings(log(not stable), stable)

    def test_settings_are_observed(self):
        for bad in (
            log().replace("UnrealEditor", "UnrealGame"),
            log().replace("VULKAN_SM6", "VULKAN_SM5"),
            log().replace("WorldNormal,", ""),
            log().replace('DumpFramesAsHDR = "1"', 'DumpFramesAsHDR = "0"'),
            log().replace('sg.TextureQuality = "2"', 'sg.TextureQuality = "1"'),
            log().replace('r.Lumen.DiffuseIndirect.Allow = "1"', ""),
        ):
            with self.assertRaises(ValueError):
                buffers.validate_settings(bad)

    def test_spectator_requires_observed_map_and_empty_player_body(self):
        actor = "0) PlayerController /Game/LS_Mod/MA_Mod03.MA_Mod03:PersistentLevel.PlayerController_0"
        observed = "\n".join([
            log(True),
            "LogLoad: LoadMap: /Game/LS_Mod/MA_Mod03?Name=Player?SpectatorOnly=1",
            actor + ".Pawn = None",
            actor + ".SpectatorPawn = SpectatorPawn'/Game/LS_Mod/MA_Mod03.MA_Mod03:PersistentLevel.SpectatorPawn_0'",
        ])
        buffers.validate_settings(observed, True, True)
        with self.assertRaises(ValueError):
            buffers.validate_settings(observed, True)
        for bad in (
            observed.replace("LogLoad: LoadMap:", "LogInit: Command Line:"),
            observed.replace("?SpectatorOnly=1", "?SpectatorOnly=0"),
            observed.replace(".Pawn = None", ".Pawn = DefaultPawn_0"),
            observed.replace(".SpectatorPawn_0", ".DefaultPawn_0"),
            observed.replace("PlayerController_0", "PlayerController_1", 1),
        ):
            with self.assertRaises(ValueError):
                buffers.validate_settings(bad, True, True)
        commands = buffers.commands(True, True)
        self.assertLess(len(",".join(commands)), 8192)
        self.assertEqual(len([s for s in commands if "getall PlayerController " in s]), 2)

    def test_spectator_changes_only_original_player_pixels(self):
        import numpy as np
        from ue_spectator import difference

        camera = dict(ue={"position_cm": [0, 0, 0]}, ue_cm_to_pixel=np.eye(3).tolist())
        spawn = np.array([.5, .5, 1]) * (100 / np.sqrt(1.5))
        old = np.array([[1., 10.]])
        new = np.array([[10., 10.]])
        report = difference(old, new, camera, spawn)
        self.assertEqual(report["changedDepthPixels"], 1)
        self.assertEqual(report["changedOutside"], 0)
        self.assertEqual(report["boundsInclusive"], [0, 0, 0, 0])
        with self.assertRaisesRegex(ValueError, "still visible"):
            difference(old, old, camera, spawn)
        with self.assertRaisesRegex(ValueError, "outside"):
            difference(old, new + 1, camera, spawn)
        with self.assertRaisesRegex(ValueError, "dimensions"):
            difference(old, new.T, camera, spawn)

    def test_capture_commands(self):
        for stable in (False, True):
            commands = buffers.commands(stable)
            self.assertLess(len(",".join(commands)), 8192)
            events = [line.replace("defer ", "") for line in commands]
            self.assertEqual(events.count("shot"), 2)
            self.assertEqual(events.count("getall PlayerCameraManager CameraCachePrivate"), 2)
            self.assertLess(events.index("viewactor CineCameraActor_1"), events.index("shot"))
            self.assertGreater(events.index("viewactor CineCameraActor_0"), events.index("shot"))
            self.assertEqual(events[-1], "quit")
            self.assertEqual("r.AntiAliasingMethod 0" in events, stable)

    def test_capture_format(self):
        good = {"width": 1920, "height": 1080, "codec_name": "exr", "pix_fmt": "gbrapf16le"}
        buffers.check_stream(good, True)
        for override in ({"pix_fmt": "rgb24"}, {"width": 960}, {"codec_name": "png"}):
            with self.assertRaises(ValueError):
                buffers.check_stream(good | override, True)


if __name__ == "__main__":
    unittest.main()
