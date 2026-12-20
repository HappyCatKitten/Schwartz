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
