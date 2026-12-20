"""Report colour changes against the original, uncropped, packaged UE frames."""
import argparse
import json
from pathlib import Path
import sys
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "Parity"))
from still_errors import full, read_png, rgb_sum


def compare(refs, paired, prefix):
    report = {}
    for name in ("Street", "Bridge"):
        target, original = read_png(refs / f"UE {name}.png")
        stats = {"reference": original}
        for mode in ("before", "after"):
            data, details = read_png(paired / f"{prefix}-{name.lower()}-{mode}.png")
            diff = np.subtract(data, target, dtype=np.int16)
            stats[mode] = {"image": details, "metrics": full(diff, rgb_sum(diff))}
        report[name] = stats
    return report


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("reference", type=Path)
    p.add_argument("paired", type=Path)
    p.add_argument("prefix", type=str)
    args = p.parse_args()
    print(json.dumps(compare(args.reference, args.paired, args.prefix), indent=2, allow_nan=False))
