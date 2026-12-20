"""CPU-only checks for browser film evidence. No capture is required."""
import copy
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import film_report as film


def fixture():
    meta = dict(backend="webgpu", quality=3, taa=True, origin=[0]*6, fps=60, size=[1920,1080],
                warmup=32, lamp={}, indexSha256="a"*64, routeSha256="b"*64)
    return dict(meta=meta, captures=[dict(frame=i, sha256=f"{i:064x}") for i in range(60)],
                samples=[dict(frame=f, cameraLE="a"*48) for f in (0,1,26)])


class FilmTests(unittest.TestCase):
    def test_entire_prefix_and_all_differences(self):
        full = fixture()
        other = copy.deepcopy(full)
        for i in (0, 17, 59):
            other["captures"][i]["sha256"] = "f"*64
        other["samples"][2]["cameraLE"] = "0"*48
        result = film.compare(full, other)
        self.assertEqual(result["matchedFrames"], 57)
        self.assertEqual(result["differentFrames"], [0, 17, 59])
        self.assertEqual(result["differentTelemetry"], [26])

    def test_no_incompatible_runs(self):
        a,b = fixture(),fixture()
        b["meta"]["taa"] = False
        with self.assertRaisesRegex(ValueError, "taa"):
            film.compare(a,b)
        b["captures"][7]["frame"] = 6
        with self.assertRaisesRegex(ValueError, "duplicate"):
            film.hashes(b)

    def test_b_frame_presentation_order_and_missing_stamp(self):
        stream = dict(codec_name="h264",pix_fmt="yuv420p",width=1920,height=1080,
                      r_frame_rate="60/1",avg_frame_rate="60/1",nb_frames="3",
                      duration=".05",time_base="1/15360")
        packets = [dict(pts=i*256,duration=256) for i in (0,2,1)]
        def probe():
            return json.dumps(dict(streams=[stream],packets=packets))
        with patch("film_report.subprocess.check_output", return_value=probe()):
            self.assertEqual(film.stream(Path("film.mp4"),3)["width"],1920)
        packets[-1]["pts"] = 512
        with patch("film_report.subprocess.check_output", return_value=probe()):
            with self.assertRaisesRegex(ValueError, "Presentation"):
                film.stream(Path("film.mp4"),3)


if __name__ == "__main__":
    unittest.main()
