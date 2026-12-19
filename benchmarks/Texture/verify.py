#!/usr/bin/env python3
"""Compare the analytic native tile demand with the browser's clipped panel."""
import argparse
import csv
import json
from pathlib import Path


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def verify(directory):
    native = directory/"native" if (directory/"native/native.json").is_file() else directory
    n = json.loads((native/"native.json").read_text())
    b = json.loads((directory/"browser.json").read_text())
    check(n["texture"] == b["build"]["texture"] and n["level_sha256"] == b["build"]["level_sha256"],
          "Use reports for identical input files")
    same = n["images"]["streamed"]
    check(n["images"]["embedded"] == same == n["images"]["explicit"], "Native delivery differs")
    for mode in ("streamed", "offline"):
        view = b["parity"][mode]
        check(view["totalRead"] == same["total_read"] and view["resident"] == same["resident"],
              "Static selection differs by delivery path")
    pan = b["pan"]
    samples = [dict(zip(pan["columns"], row, strict=True)) for row in pan["samples"]]
    with (native/"updates.csv").open(newline="") as file:
        rows = list(csv.DictReader(file))
    check(len(samples) == 129 and len(rows) == 8*len(samples), "Incomplete sweep")
    for i, row in enumerate(rows):
        frame = i % len(samples)
        sample = samples[frame]
        check(int(row["frame"]) == frame == sample["frame"], "Frame sequence differs")
        check(sample["demanded"] == int(row["demanded"]), f"UV demand differs at frame {frame}")
        check(sample["resident"] <= 10 and sample["uploads"] <= 2 and not sample["limited"],
              f"Unexpected tile pressure at frame {frame}")
    # Delays can affect eviction and re-request order. Only require exact
    # per-frame demand plus a complete view after the final transfers.
    check(not pan["final"]["fallbacks"] and not pan["final"]["totalFaults"], "Incomplete final view")
    print("All 129 poses agree with the native predictor across eight passes.")
    print("Pan bytes read in the browser and native probe",
          pan["final"]["totalRead"], n["sweep"]["last"]["total_read"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path(__file__).parent)
    verify(parser.parse_args().directory)
