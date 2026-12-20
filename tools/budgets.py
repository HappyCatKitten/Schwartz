#!/usr/bin/env python3
"""Check resolved build and raw browser measurements against a game's [budget]."""
import argparse
import json
import math
from pathlib import Path
import sys
import tomllib

# Keep these names in sync with web/profile.js. tests/profile.mjs checks both tables.
BUILD = set("""
wasm_bytes embedded_wasm_bytes host_js_bytes sdk_host_js_bytes sdk_bytes
html_bytes native_bytes webp_layers webp_bytes paged_bytes initial_bytes modules
""".split())
MODULE_LISTS = {"require_modules", "forbid_modules"}
CLOCKS = ("cpu_ms", "gpu_ms", "frame_interval_ms")
TIMINGS = {f"{key}_{suffix}" for key in CLOCKS for suffix in ("max", "p95")}
MINIMA = {"min_frames", "min_gpu_samples"}
BASE = set("wasm_memory_bytes draw_calls triangles main_triangles passes visible objects".split())
EXTRA = {
    "virtual_geometry": {
        "geometry_pages", "geometry_bytes", "geometry_uploads", "geometry_pending",
        "geometry_fallbacks", "geometry_faults", "geometry_uploaded_bytes",
    },
    "texture_stream": {
        "texture_pages", "texture_bytes", "texture_uploads", "texture_pending",
        "texture_fallbacks", "texture_faults", "texture_read_bytes",
    },
    "partition": {
        "partition_cells", "partition_bytes", "partition_actors", "partition_proxies",
        "partition_pending", "partition_fallbacks", "partition_faults", "partition_read_bytes",
    },
    "shadow_pages": {
        "shadow_pages", "shadow_requested", "shadow_drawn", "shadow_hits",
        "shadow_refreshed", "shadow_evicted",
    },
    "radiance": {"radiance_bytes", "radiance_active", "radiance_occupied", "radiance_updates"},
}
PEAKS = BASE.union(*EXTRA.values())
RUNTIME = PEAKS | MINIMA | TIMINGS
MAX_FRAMES = 2048
MAX_INTEGER = 2**53-1


def _number(key, value, *, fractional=False, maximum=MAX_INTEGER):
    if (type(value) not in (int, float) or not 0 <= value <= maximum
            or (not fractional and int(value) != value)):
        units = "number" if fractional else "integer"
        raise ValueError(f"{key} must be a nonnegative {units} no greater than {maximum}")
    return value if fractional else int(value)


def _modules(key, items, known=None):
    if not isinstance(items, list) or not all(isinstance(s, str) and s for s in items):
        raise ValueError(f"{key} must be a list of module names")
    if len(set(items)) != len(items):
        raise ValueError(f"Duplicate module in {key}")
    if known is not None and (unknown := set(items) - set(known)):
        raise ValueError(f"Unknown module in {key}: {', '.join(sorted(unknown))}")
    return sorted(items)


def validate(settings, known_modules):
    """Reject misspelled keys, invalid ranges, booleans and contradictory requirements."""
    if not isinstance(settings, dict):
        raise ValueError("Expected a [budget] table")
    if unknown := settings.keys() - (BUILD | MODULE_LISTS | RUNTIME):
        raise ValueError(f"Unknown [budget] keys: {', '.join(sorted(unknown))}")
    result = {}
    for key, value in settings.items():
        name = f"budget.{key}"
        if key in MODULE_LISTS:
            result[key] = _modules(name, value, known_modules)
        else:
            result[key] = _number(name, value, fractional=key in TIMINGS,
                                  maximum=MAX_FRAMES if key in MINIMA else MAX_INTEGER)
    if set(result.get("require_modules", [])) & set(result.get("forbid_modules", [])):
        raise ValueError("A module cannot be both required and forbidden in [budget]")
    return result


def runtime(settings):
    """Only numeric browser limits are injected into a profiling build."""
    return {key: value for key, value in settings.items() if key in RUNTIME}


def _build_values(report):
    if not isinstance(report, dict):
        raise ValueError("Expected a Schwartz build report")
    modules = _modules("build.modules", report.get("modules"))
    values = {key: _number(f"build.{key}", report[key]) for key in BUILD & report.keys()
              if key not in {"modules", "paged_bytes", "initial_bytes"}}
    records = report.get("geometry", [])
    if not isinstance(records, list):
        raise ValueError("Expected a list in build.geometry")
    records = records + [report[key] for key in ("partition", "texture") if key in report]
    values.update(modules=len(modules), require_modules=modules, forbid_modules=modules,
                  paged_bytes=0, initial_bytes=0)
    for record in records:
        if not isinstance(record, dict):
            raise ValueError("Expected a paged asset record")
        size = _number("asset.bytes", record.get("bytes"))
        initial = _number("asset.initial_bytes", record.get("initial_bytes"), maximum=size)
        values["paged_bytes"] += size
        values["initial_bytes"] += initial
    return values


def _profile_values(profile, modules):
    """Recompute peaks and nearest-rank P95 from retained samples. Ignore cached verdicts."""
    if (not isinstance(profile, dict) or type(profile.get("version")) is not int
            or profile["version"] != 1):
        raise ValueError("Expected a version 1 Schwartz browser profile")
    features = _modules("profile.modules", profile.get("modules"))
    if modules is not None and features != modules:
        raise ValueError("Profile and build have different modules")
    rows = profile.get("samples")
    capacity = _number("profile.capacity", profile.get("capacity"), maximum=MAX_FRAMES)
    recorded = _number("profile.recorded", profile.get("recorded"))
    frames = _number("profile.frames", profile.get("frames"), maximum=MAX_FRAMES)
    if not isinstance(rows, list) or not capacity or not 0 < len(rows) <= capacity:
        raise ValueError("Expected 1..capacity frame samples in the profile")
    if frames != len(rows) or frames != min(capacity, recorded):
        raise ValueError("Incomplete browser profile frame window")
    peaks = BASE.union(*(EXTRA[name] for name in features if name in EXTRA))
    values = {}
    timings = {key: [] for key in CLOCKS}
    has_intervals = any("frame_interval_ms" in row for row in rows if isinstance(row, dict))
    for expected, row in enumerate(rows, recorded-frames+1):
        if not isinstance(row, dict):
            raise ValueError("Invalid browser profile sample")
        frame = _number("frame", row.get("frame"))
        if frame != expected:
            raise ValueError("Expected consecutive browser profile frame numbers")
        if (row.get("gpu_state") == "ready") != (row.get("gpu_ms") is not None):
            raise ValueError("GPU samples must have a matching timer result")
        for key in peaks:
            values[key] = max(values.get(key, 0), _number(key, row.get(key)))
        for key, samples in timings.items():
            # Older v1 captures have no host cadence. New captures omit only
            # the interval before the very first recorded draw, never the first retained draw.
            if key == "frame_interval_ms":
                if not has_intervals:
                    continue
                if frame == 1 and key in row and row[key] is None:
                    continue
            if key == "gpu_ms" and key in row and row[key] is None:
                continue
            samples.append(_number(key, row.get(key), fractional=True))
    for key, samples in timings.items():
        if samples:
            values[key+"_p95"] = sorted(samples)[math.ceil(len(samples)*95/100)-1]
            values[key+"_max"] = max(samples)
    values.update(min_frames=len(rows), min_gpu_samples=len(timings["gpu_ms"]))
    return values


def evaluate(settings, report=None, profile=None, *, strict=False):
    """Generated targets and runtime limits are deferred until their evidence is provided."""
    if not settings:
        return {}
    values = _build_values(report) if report is not None else {}
    if profile is not None:
        values.update(_profile_values(profile, values.get("require_modules")))
    checks = {}
    for key, limit in sorted(settings.items()):
        actual = values.get(key)
        if actual is None:
            status = "unavailable" if strict or (profile is not None and key in RUNTIME) else "deferred"
        else:
            if key == "require_modules":
                ok = set(limit) <= set(actual)
            elif key == "forbid_modules":
                ok = not set(limit).intersection(actual)
            else:
                ok = actual >= limit if key in MINIMA else actual <= limit
            status = "pass" if ok else "fail"
        checks[key] = dict(limit=limit, actual=actual, status=status)
    statuses = {item["status"] for item in checks.values()}
    status = next(s for s in ("fail", "unavailable", "deferred", "pass") if s in statuses)
    return dict(status=status, checks=checks)


def enforce(report):
    """Raise after the packager has had a chance to write a diagnostic report."""
    errors = []
    for key, item in report.get("budget", {}).get("checks", {}).items():
        if item["status"] in ("fail", "unavailable"):
            errors.append(f"{key} measured {item['actual']}, limit {item['limit']}")
    if errors:
        raise ValueError("Budget failed: " + " | ".join(errors))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True, help="Game TOML with a [budget] table")
    parser.add_argument("--build", type=Path, help="JSON emitted by build.py --report")
    parser.add_argument("--profile", type=Path, help="JSON emitted by engine.stopProfile()")
    args = parser.parse_args(argv)
    try:
        if not (args.build or args.profile):
            raise ValueError("Supply --build, --profile or both")
        manifest = tomllib.loads(args.game.read_text(encoding="utf-8"))
        features = tomllib.loads((Path(__file__).resolve().parents[1] / "Cargo.toml").read_text())
        modules = set(features["features"]) - {"default", "desktop", "mesh_replay", "lifecycle"}
        settings = validate(manifest.get("budget", {}), modules)
        if not settings:
            raise ValueError("No limits found in [budget]")
        evidence = {}
        for key, path in (("report", args.build), ("profile", args.profile)):
            if path:
                data = json.loads(path.read_text(encoding="utf-8"))
                if not isinstance(data, dict):
                    raise ValueError(f"Expected a JSON object in {path}")
                evidence[key] = data
        result = evaluate(settings, strict=True, **evidence)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2))
    return 0 if result["status"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
