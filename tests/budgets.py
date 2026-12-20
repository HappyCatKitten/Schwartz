"""Run with python3 tests/budgets.py. No Cargo target or browser required."""
import contextlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import build
from tools import budgets


def capture():
    rows = []
    for frame in range(1, 21):
        row = dict.fromkeys(budgets.BASE, 0)
        row.update(frame=frame, cpu_ms=frame, gpu_ms=frame / 2 if frame % 2 else None,
                   gpu_state="ready" if frame % 2 else "pending",
                   draw_calls=frame, triangles=frame*100, wasm_memory_bytes=65536)
        rows.append(row)
    return dict(version=1, capacity=20, recorded=20, frames=20,
                modules=["profiling", "renderer"], samples=rows,
                metrics={"triangles": {"max": 0}}, budget={"status": "pass"})


class BudgetTests(unittest.TestCase):
    def test_validate(self):
        for bad in [None, "bad", [], {"unknown": 1}, {"draw_calls": True},
                    {"sdk_bytes": -1}, {"modules": 2.5}, {"min_frames": 2049},
                    {"gpu_ms_p95": float("nan")}, {"cpu_ms_p95": float("inf")},
                    {"min_gpu_samples": "one"}, {"wasm_bytes": 2**53},
                    {"require_modules": "profiling"}, {"forbid_modules": ["typo"]},
                    {"require_modules": ["renderer", "renderer"]},
                    {"require_modules": ["renderer"], "forbid_modules": ["renderer"]}]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                budgets.validate(bad, build.MODULES)
        valid = dict(draw_calls=0, cpu_ms_p95=16.67, min_frames=2048, sdk_bytes=42,
                     require_modules=["profiling"])
        self.assertEqual(budgets.validate(valid, build.MODULES), valid)
        self.assertEqual(budgets.runtime(valid), dict(draw_calls=0, cpu_ms_p95=16.67, min_frames=2048))

    def test_page_totals_and_exact_build_limits(self):
        def record(n):
            return dict(bytes=n*1000, initial_bytes=n*100)
        report = dict(modules=["renderer", "profiling"], geometry=[record(1), record(2)],
                      partition=record(3), texture=record(4), wasm_bytes=1000,
                      embedded_wasm_bytes=600, host_js_bytes=50, sdk_bytes=900)
        limits = dict(modules=2, require_modules=["renderer"], forbid_modules=["worlds"],
                      paged_bytes=10000, initial_bytes=1000, wasm_bytes=1000,
                      embedded_wasm_bytes=600, host_js_bytes=50, sdk_bytes=900)
        self.assertEqual(budgets.evaluate(limits, report)["status"], "pass")
        for key, limit in limits.items():
            smaller = ["audio"] if key == "require_modules" else (
                ["renderer"] if key == "forbid_modules" else limit-1)
            with self.subTest(key=key):
                verdict = budgets.evaluate({key: smaller}, report)
                self.assertEqual(verdict["status"], "fail")
                with self.assertRaisesRegex(ValueError, key):
                    budgets.enforce({"budget": verdict})
        report["texture"]["initial_bytes"] = 4001
        with self.assertRaises(ValueError):
            budgets.evaluate(limits, report)

    def test_deferred_targets_and_runtime(self):
        budgets.enforce({"modules": []})
        self.assertEqual(budgets.evaluate({}, None), {})
        limits = dict(native_bytes=80, draw_calls=10, modules=3)
        verdict = budgets.evaluate(limits, {"modules": ["renderer"]})
        self.assertEqual(verdict["status"], "deferred")
        budgets.enforce({"budget": verdict})
        strict = budgets.evaluate(limits, {"modules": ["renderer"]}, strict=True)
        self.assertEqual(strict["status"], "unavailable")
        with self.assertRaisesRegex(ValueError, "native_bytes"):
            budgets.enforce({"budget": strict})

    def test_recomputes_quantiles_peaks_and_missing_values(self):
        profile = capture()
        limits = dict(min_frames=20, min_gpu_samples=10, triangles=2000, cpu_ms_p95=19, gpu_ms_p95=9.5)
        self.assertEqual(budgets.evaluate(limits, profile=profile)["status"], "pass")
        for key, limit in limits.items():
            with self.subTest(key=key):
                limit += 1 if key in budgets.MINIMA else -1
                self.assertEqual(budgets.evaluate({key: limit}, profile=profile)["status"], "fail")
        for row in profile["samples"]:
            row.update(gpu_ms=None, gpu_state="unsupported")
        verdict = budgets.evaluate(limits, profile=profile)
        self.assertEqual(verdict["checks"]["min_gpu_samples"]["status"], "fail")
        self.assertEqual(verdict["checks"]["gpu_ms_p95"]["status"], "unavailable")
        self.assertEqual(budgets.evaluate({"texture_pages": 20}, profile=profile)["status"], "unavailable")


    def test_frame_spike_and_legacy_profile(self):
        profile = capture()
        limits = dict(frame_interval_ms_max=35, frame_interval_ms_p95=18,
                      gpu_ms_max=9.5, cpu_ms_max=20)
        legacy = budgets.evaluate(limits, profile=profile)["checks"]
        self.assertEqual(legacy["frame_interval_ms_max"]["status"], "unavailable")
        self.assertEqual(legacy["gpu_ms_max"]["status"], "pass")
        rows = profile["samples"]
        for row in rows:
            row["frame_interval_ms"] = 16
        rows[0]["frame_interval_ms"] = None
        # A cropped window still includes the interval leading into its first retained draw.
        profile.update(capacity=19, frames=19, samples=rows[1:])
        rows[1]["frame_interval_ms"] = 91
        checks = budgets.evaluate(limits, profile=profile)["checks"]
        self.assertEqual(checks["frame_interval_ms_max"]["actual"], 91)
        self.assertEqual(checks["frame_interval_ms_max"]["status"], "fail")
        for value in (None, -1, True, float("inf")):
            rows[1]["frame_interval_ms"] = value
            with self.assertRaises(ValueError):
                budgets.evaluate(limits, profile=profile)
        del rows[1]["frame_interval_ms"]
        with self.assertRaises(ValueError):
            budgets.evaluate(limits, profile=profile)

    def test_incomplete_capture_is_rejected(self):
        def bad(**kwargs):
            with self.assertRaises(ValueError):
                budgets.evaluate({"triangles": 2000}, profile={**capture(), **kwargs})
        for version in [2, True, None]:
            bad(version=version)
        for capacity in [0, 10, 2049]:
            bad(capacity=capacity)
        bad(modules=["texture_stream"])
        bad(samples=[])
        bad(frames=19)
        bad(recorded=21)
        bad(samples=capture()["samples"][:-1])
        for changes in [dict(cpu_ms=None), dict(triangles=-1), dict(gpu_ms=True),
                        dict(frame=6), dict(gpu_state="ready"), dict(wasm_memory_bytes=float("inf"))]:
            rows = capture()["samples"]
            rows[1].update(changes)
            bad(samples=rows)
        with self.assertRaisesRegex(ValueError, "different modules"):
            budgets.evaluate({"triangles": 2000}, {"modules": ["renderer"]}, capture())


class CommandTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.game = self.root / "game.toml"
        self.report = self.root / "build.json"

    def run_script(self, *args):
        return subprocess.run([sys.executable, *args], cwd=ROOT, capture_output=True, text=True)

    def test_plan_and_explain_enforce_resolved_dependencies(self):
        for option in ("--plan", "--explain"):
            with self.subTest(option=option):
                for cap, status in [(4, "fail"), (5, "deferred")]:
                    self.game.write_text('[engine]\nmodules = ["profiling"]\n[budget]\n'
                                         f'modules = {cap}\nsdk_bytes = 12\n')
                    result = self.run_script("build.py", option, "--game", self.game,
                                             "--report", self.report)
                    self.assertEqual(result.returncode, 2 if status == "fail" else 0, result.stderr)
                    report = json.loads(self.report.read_text())
                    self.assertEqual(report["budget"]["status"], status)
                    self.assertEqual(report["budget"]["checks"]["modules"]["actual"], 5)
                    if option == "--plan":
                        self.assertEqual(json.loads(result.stdout), report)
                    else:
                        self.assertIn("profiling", result.stdout)
                    if status == "fail":
                        self.assertIn("Budget failed", result.stderr)
        self.game.write_text('[engine]\nmodules=["profiling"]\n[budget]\nforbid_modules=["scene"]\n')
        result = self.run_script("build.py", "--plan", "--game", self.game)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("forbid_modules", result.stderr)

    def test_packaging_writes_report_before_failure_and_strips_inactive_features(self):
        # Exercise the actual packager with a tiny stand-in artifact.
        wasm = self.root / "engine.wasm"
        wasm.write_bytes(b"\0asm\x01\0\0\0")
        sdk = self.root / "game.mjs"
        for enabled in (False, True):
            modules = '["profiling"]' if enabled else '[]'
            limits = "[budget]\nsdk_bytes=0\ncpu_ms_p95=8.33\n" if enabled else ""
            self.game.write_text(f"[engine]\nmodules={modules}\n" + limits)
            args = ["build.py", "--game", str(self.game), "--sdk", str(sdk), "--sdk-only",
                    "--report", str(self.report), "--compact"]
            out = io.StringIO()
            with (patch.object(build, "build", return_value=wasm), patch.object(sys, "argv", args),
                  contextlib.redirect_stderr(out), contextlib.redirect_stdout(out)):
                if enabled:
                    with self.assertRaises(SystemExit):
                        build.main()
                    self.assertIn("Budget failed", out.getvalue())
                else:
                    build.main()
            result = json.loads(self.report.read_text())
            self.assertEqual(result["sdk_bytes"], sdk.stat().st_size)
            self.assertEqual(result["wasm_bytes"], len(wasm.read_bytes()))
            self.assertEqual("budget" in result, enabled)
            runtime = sdk.read_text()
            for word in ("class GameProfiler", "startProfile(", "SCHWARTZ_BUDGET", "cpu_ms_p95"):
                self.assertEqual(word in runtime, enabled)
            self.assertNotIn("geometryReplies", runtime)
            if enabled:
                self.assertEqual(result["budget"]["status"], "fail")
                self.assertIn('"cpu_ms_p95":8.33', runtime)

    def test_strict_cli_exit_codes(self):
        profile = self.root / "profile.json"
        profile.write_text(json.dumps(capture()))
        self.report.write_text(json.dumps(dict(modules=["renderer", "profiling"], sdk_bytes=100)))
        for text, code in [("triangles=2000", 0), ("triangles=1999", 1),
                           ("texture_pages=1", 1), ("typo=1", 2)]:
            with self.subTest(text=text):
                self.game.write_text("[budget]\nsdk_bytes=100\n"+text+"\n")
                result = self.run_script("tools/budgets.py", "--game", self.game,
                                         "--profile", profile, "--build", self.report)
                self.assertEqual(result.returncode, code, result.stderr)
        self.game.write_text("[budget]\nsdk_bytes=100\nmin_frames=10\n")
        result = self.run_script("tools/budgets.py", "--game", self.game, "--build", self.report)
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["status"], "unavailable")


if __name__ == "__main__":
    unittest.main()
