"""Tiny unit-test inputs exercise the parser. They are never published as measurements."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import ue_csv


class TestProfile(unittest.TestCase):
    def read(self, text, **opts):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "test.csv"
            path.write_bytes(text.encode("utf-8"))
            return ue_csv.read_profile(path, **opts)

    def test_trace_keeps_alignment_but_excludes_metadata(self):
        src = ("events,FrameTime,GPUTime,DrawCall/Shadow\n"
               "start,9,6,2\nprivate,12,,1\nlighting,0,9,3\nend,14,10,2\n")
        out = self.read(src, start=1, stop=4, trace=True)
        self.assertEqual(out["traceMs"], {"FrameTime": [12, None, 14], "GPUTime": [None, 9, 10]})
        self.assertNotIn("private", json.dumps(out))
        self.assertNotIn("traceMs", self.read(src))

    def test_select_rows_and_count(self):
        src = ("events,FrameTime,RHI/DrawCalls,GPU/LumenProbe,DrawCall/Shadow\n"
               "Start,99,10,3,10\n"
               ",10,20,0,0\n"
               ",20,40,4,0\n"
               ",30,60,8,1\n"
               "Last,400,0,0,2\n")
        x = self.read(src, start=1, stop=4)
        self.assertEqual(x["sourceSha256"], hashlib.sha256(src.encode()).hexdigest())
        self.assertEqual(x["capturedRows"], 5)
        self.assertEqual(x["frameMs"]["mean"], 20)
        self.assertEqual(x["frameMs"]["throughputFps"], 50)
        self.assertEqual(x["frameMs"]["overBudget"], 2)
        self.assertEqual(x["frameMs"]["p95"], 30)
        self.assertEqual(x["frameMs"]["worst"]["row"], 3)
        self.assertEqual(x["gpuMs"]["GPU/LumenProbe"]["positive"], 2)
        self.assertEqual(x["drawCounts"]["DrawCall/Shadow"]["positive"], 1)
        self.assertEqual(x["rhiCounts"]["RHI/DrawCalls"]["median"], 40)

    def test_final_header_and_missing_values(self):
        src = ("\ufeffEVENTS,FrameTime\r\n"
               ",0\r\n"
               '"usr,private",11,3,0\r\n'
               ",9,,1\r\n"
               "EVENTS,FrameTime,GPU/Nanite,DrawCall/Other\r\n"
               "[HasHeaderRowAtEnd],1,[commandline],private\r\n")
        x = self.read(src)
        self.assertEqual(x["frameMs"]["missing"], 1)
        self.assertEqual(x["gpuMs"]["GPU/Nanite"]["missing"], 2)
        self.assertEqual(x["drawCounts"]["DrawCall/Other"]["positive"], 1)
        self.assertNotIn("private", json.dumps(x))
        self.assertEqual(x["featureEvidence"]["Nanite"]["gpuMs"], ["GPU/Nanite"])

    def test_large_startup_event_and_footer(self):
        src = ("EVENTS,FrameTime\n" + "e"*166711 + ",14\n"
               ",16\nEVENTS,FrameTime\n[HasHeaderRowAtEnd],1,[commandline],private\n")
        x = self.read(src)
        self.assertEqual(x["frameMs"]["median"], 15)
        self.assertLess(len(json.dumps(x)), 2000)
        self.assertEqual(x["capturedRows"], 2)

    def test_ambiguous_interleaved_header(self):
        with self.assertRaises(ValueError):
            self.read("events,FrameTime,GPU/Shadow\n,8,2\nevents,GPU/Shadow,FrameTime\n")

    def test_bad_samples(self):
        for v in ("NaN", "inf", "missing", "-1"):
            with self.subTest(v=v), self.assertRaises(ValueError):
                self.read(f"events,FrameTime,GPU/Shadow\n,10,{v}\n")
        with self.assertRaises(ValueError):
            self.read("events,FrameTime\n,0\n")
        with self.assertRaises(ValueError):
            self.read("events,FrameTime,FrameTime\n,1,1\n")

    def test_bad_intervals(self):
        for a,b in ((1,0), (-1,2), (1,1), (0,10), (99,None)):
            with self.subTest(a=a,b=b), self.assertRaises(ValueError):
                self.read("events,FrameTime\n,10\n,20\n",start=a,stop=b)

    def test_never_infer_invocations_from_gpu(self):
        x = self.read("events,FrameTime,COUNTS/GPU/TSR,GPU/TSR\n,8,1,0\n,8,1,0\n")
        self.assertEqual(x["drawCounts"], {})
        self.assertEqual(x["featureEvidence"]["temporal reconstruction"]["gpuMs"], [])
        self.assertEqual(x["gpuMs"]["GPU/TSR"]["positive"], 0)
        self.assertTrue(any("constant" in s for s in x["warnings"]))

    def test_unsupported(self):
        for t in ("", "A,B\n1,2\n", "a\x00,b", "events,\n,9\n"):
            with self.subTest(t=t), self.assertRaises(ValueError):
                self.read(t)


if __name__ == "__main__":
    unittest.main()
