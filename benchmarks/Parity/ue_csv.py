#!/usr/bin/env python3
"""Read an untampered UE CSV profile. Do not copy events or machine metadata.

Statistics are over an explicit half-open interval of capture rows. Missing
samples are not zeroes. A GPU timing is not a GPU draw count or proof of the
feature's contribution to display pixels. The report never sums GPU scopes.
"""
import argparse
from array import array
import csv
import hashlib
import json
import math
from pathlib import Path
import re


MAX_RECORDS = 2_000_000
MAX_COLUMNS = 8_192
MAX_LINE = 1024 * 1024
MAX_SAMPLES = 4_000_000
FRAME = {
    "frametime", "gamethreadtime", "renderthreadtime", "rhithreadtime",
    "gputime", "gpuframetime", "gpu0time", "gpu1time", "presenttime",
    "gamethreadtimecriticalpath", "renderthreadtimecriticalpath",
}
DRAW_COUNTS = {"rhi/drawcalls", "rhi/primitivesdrawn"}
FEATURES = {
    "Lumen": r"lumen",
    "Nanite": r"nanite",
    "virtual shadows": r"virtualshadow|/vsm",
    "temporal reconstruction": r"temporalsuperresolution|/tsr",
}
# Public results contain only pass names from code, never filenames or events.
NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_ ().:+,~&\[\]%-]{0,155}")


def metric(name):
    """Recognise only time and draw/counter columns with defined units."""
    folded = name.casefold()
    if folded in FRAME:
        return "wallMs" if folded == "frametime" else "timersMs"
    if folded in DRAW_COUNTS:
        return "rhiCounts"
    category, sep, stat = name.partition("/")
    if not sep or not NAME.fullmatch(stat):
        return None
    if re.fullmatch(r"GPU\d*", category, flags=re.I):
        return "gpuMs"
    if category.casefold() == "drawcall":
        return "drawCounts"
    return None


def rows(stream):
    stream.seek(0)
    # CSV profiler events escape embedded separators and newlines. Refuse
    # arbitrarily large records and non-CSV formats instead of loading the file.
    line_no = 0
    while True:
        line = stream.readline(MAX_LINE + 1)
        if not line:
            return
        if len(line) > MAX_LINE:
            raise ValueError("CSV record exceeds 1 MiB")
        if b"\x00" in line:
            raise ValueError("Expected a text profile. Set -csvCompression=0")
        line_no += 1
        if line_no > MAX_RECORDS:
            raise ValueError("Profile exceeds the row budget")
        # A boot capture may start with a very long EVENTS cell.
        if line.startswith(b"[HasHeaderRowAtEnd]"):
            return
        limit = csv.field_size_limit(MAX_LINE)
        try:
            row = next(csv.reader([line.decode("utf-8-sig", "replace")]))
        finally:
            csv.field_size_limit(limit)
        if len(row) > MAX_COLUMNS:
            raise ValueError("Profile exceeds the column budget")
        if row and any(row):
            yield line_no, row


def layout(stream):
    """The trailing header can append columns introduced during profiling."""
    headers = []
    end = None
    for line, row in rows(stream):
        if row[0].strip().casefold() in ("events", "frametime"):
            headers.append((line, [s.strip() for s in row]))
            if len(headers) > 2:
                raise ValueError("Expected a single CSV capture")
    if not headers:
        raise ValueError("No UE CSV header")
    first = headers[0][0]
    names = headers[-1][1]
    if len(headers) == 2:
        end = headers[1][0]
        if names[:len(headers[0][1])] != headers[0][1]:
            raise ValueError("Profile changes column order mid-capture")

    cols = {}
    seen = set()
    for i, name in enumerate(names):
        category = metric(name)
        if category:
            if name.casefold() in seen:
                raise ValueError("Duplicate timing or count column")
            cols[i] = (name, category)
            seen.add(name.casefold())
    if "frametime" not in seen:
        raise ValueError("No FrameTime column in final CSV header")
    return first, end, len(names), cols


def summary(samples, total):
    """Summarise reported values, including explicit zeroes."""
    if not samples:
        return {"reported": 0, "positive": 0, "missing": total}
    ordered = sorted(samples)
    n = len(ordered)

    def percentile(p):
        return ordered[(n*p + 99)//100 - 1]

    positive = sum(v > 0 for v in ordered)
    median = (ordered[(n-1)//2] + ordered[n//2]) / 2
    return {
        "reported": n, "positive": positive, "missing": total-n,
        "mean": round(math.fsum(ordered) / n, 6), "median": round(median, 6),
        "p95": percentile(95), "p99": percentile(99), "max": ordered[-1],
    }


def read_profile(path, start=0, stop=None, target_hz=60, *, trace=False):
    if start < 0 or stop is not None and stop <= start:
        raise ValueError("Use a nonempty interval [start, stop)")
    if target_hz <= 0 or target_hz > 1000:
        raise ValueError("Frame budget must be between 1 and 1000 Hz")
    path = Path(path)
    sha = hashlib.sha256()
    n = selected = 0
    with path.open("rb") as stream:
        first, end, width, columns = layout(stream)
        data = {col: array("d") for col in columns}
        series = {col: [] for col, (name, category) in columns.items()
                  if trace and (category == "wallMs" or name == "GPUTime")}
        worst = None
        for line, row in rows(stream):
            if line <= first:
                continue
            if end is not None and line >= end:
                break
            if re.fullmatch(r"\[[A-Za-z0-9_-]+\]", row[0]) and len(row) > 2 and row[2].startswith("["):
                break
            if len(row) > width and any(row[width:]):
                raise ValueError(f"Data exceeds header width at CSV line {line}")
            n += 1
            if n-1 < start or (stop is not None and n-1 >= stop):
                continue
            selected += 1
            if selected > 200_000 or selected * len(columns) > MAX_SAMPLES:
                raise ValueError("Reduce --start / --stop interval to fit the sample budget")
            for values in series.values():
                values.append(None)
            for c, (name, category) in columns.items():
                if c >= len(row) or not row[c].strip():
                    continue
                try:
                    v = float(row[c])
                except ValueError:
                    raise ValueError(f"Invalid numerical data in {name}, CSV line {line}") from None
                if not math.isfinite(v) or v < 0:
                    raise ValueError(f"Invalid numerical data in {name}, CSV line {line}")
                if category in ("rhiCounts", "drawCounts") and not v.is_integer():
                    raise ValueError(f"Fractional draw count in {name}, CSV line {line}")
                if category == "wallMs":
                    if not v:
                        continue
                    if worst is None or v > worst["ms"]:
                        worst = {"row": n-1, "ms": v}
                data[c].append(v)
                if c in series:
                    series[c][-1] = v
        stream.seek(0)
        for block in iter(lambda: stream.read(1024 * 256), b""):
            sha.update(block)
    if stop is not None and stop > n:
        raise ValueError(f"Requested stop {stop} exceeds the {n} captured rows")
    if not selected or worst is None:
        raise ValueError("No positive FrameTime samples in the interval")
    out = {
        "schema": 1, "sourceSha256": sha.hexdigest(), "capturedRows": n,
        "interval": {"start": start, "stop": start + selected, "rows": selected},
        "quantiles": "median and nearest-rank p95/p99", "timersMs": {}, "gpuMs": {},
        "drawCounts": {}, "rhiCounts": {}, "featureEvidence": {}, "warnings": [],
    }
    for c, (name, category) in columns.items():
        stats = summary(data[c], selected)
        if category == "wallMs":
            v = data[c]
            budget = 1000/target_hz
            stats.update(
                hzTarget=target_hz, overBudget=sum(x > budget for x in v),
                over50ms=sum(x > 50 for x in v), worst=worst,
                throughputFps=round(1000 * len(v) / math.fsum(v), 3),
            )
            if stats["missing"]:
                out["warnings"].append("FrameTime missing or zero on some rows")
            if max(v)-min(v) <= 0.001:
                out["warnings"].append("Nearly constant FrameTime. Check wall time independently")
            out["frameMs"] = stats
        else:
            out[category][name] = stats
    if trace:
        out["traceMs"] = {columns[c][0]: samples for c, samples in series.items()}
    for feature, expr in FEATURES.items():
        out["featureEvidence"][feature] = {
            category: [name for name, stats in out[category].items()
                       if stats["positive"] and re.search(expr, name, re.I)]
            for category in ("gpuMs", "drawCounts")
        }
    for category, name in (("rhiCounts", "RHI/DrawCalls"), ("timersMs", "GPUTime")):
        stat = out[category].get(name)
        if not stat or stat["positive"] < selected:
            out["warnings"].append(f"{name} missing or zero on some rows")
    if not any(t["positive"] for t in out["gpuMs"].values()):
        out["warnings"].append("No positive GPU scope timings reported")
    if not any(t["positive"] for t in out["drawCounts"].values()):
        out["warnings"].append("No positive per-category draw counts reported")
    out["scope"] = (
        "Individual scope timings on the primary graphics queue. "
        "Positive scopes and draw categories indicate recorded work only. "
        "FrameTime measures engine cadence, not display presentation."
    )
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    parser.add_argument("--start", type=int, default=0, help="first capture row, zero based")
    parser.add_argument("--stop", type=int, help="exclusive capture row")
    parser.add_argument("--trace", action="store_true", help="Include FrameTime and GPUTime with nulls for missing rows")
    parser.add_argument("--hz", type=int, default=60, help="frame budget only, independent of simulation")
    args = parser.parse_args()
    try:
        result = read_profile(args.profile, args.start, args.stop, args.hz, trace=args.trace)
    except (ValueError, csv.Error, OSError) as exc:
        parser.exit(2, f"{exc}\n")
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
