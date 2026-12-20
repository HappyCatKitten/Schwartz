"""Verify matching Wasm/HTTP and WebGPU streaming reports. Emit a portable summary."""
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys


def load(directory):
    return json.loads((Path(directory) / "results.json").read_text())


def trial(cpu_path, gpu_path):
    cpu, gpu = load(cpu_path), load(gpu_path)
    for key in ("inputs", "width", "height", "columns", "slot"):
        assert cpu[key] == gpu[key], key
    assert cpu["mode"] == "headless" and gpu["mode"] != "headless"
    output = {"width": gpu["width"], "height": gpu["height"], "browser": gpu["mode"]}
    for name in ("quality", "constrained"):
        host, live = cpu["results"][name], gpu["results"][name]
        for key in ("ranges", "received", "startup", "submitted", "first", "sum"):
            assert host[key] == live[key], (name, key)
        assert host["stats"]["peak"] == live["stats"]["peak"]
        assert len(host["frames"]) == len(live["frames"]) == 144
        for a, b in zip(host["frames"], live["frames"]):
            assert (a["i"], a["state"], a["usage"]) == (b["i"], b["state"], b["usage"])
            # Runtimes can differ in the last bit of atan2. Compare the exact
            # 32-bit camera input that actually reaches the Wasm engine.
            assert struct.pack("<6f", *a["camera"]) == struct.pack("<6f", *b["camera"])
        assert len(live["photos"]) == 7
        for filename, digest in live["photos"].items():
            assert Path(filename).name == filename
            data = (Path(gpu_path) / filename).read_bytes()
            assert sha256(data).hexdigest() == digest
            assert data.startswith(b"\x89PNG\r\n\x1a\n")
            assert struct.unpack_from(">II", data, 16) == (gpu["width"], gpu["height"])
        output[name] = {
            "device": live["device"],
            "frames": len(live["frames"]),
            "startupBytes": live["startup"],
            "detailBytes": live["submitted"],
            "rangeResponses": live["ranges"],
            "firstSubmitMs": round(live["stats"]["firstUsefulMs"], 2),
            "firstReadbackMs": round(live["firstReadbackMs"], 2),
            "peak": live["stats"]["peak"],
            "budget": live["stats"]["budget"],
            "tileSlots": live["stats"]["tileSlots"],
            "shadowQuality": live["stats"]["shadowQuality"],
            "firstWorkFrame": live["first"],
            "totalWork": live["sum"],
            "photos": live["photos"],
        }
    return gpu["inputs"], output


def main():
    args = sys.argv[1:]
    if not args or len(args) % 2:
        raise SystemExit("Supply pairs of headless and WebGPU result directories")
    trials = []
    inputs = None
    for i in range(0, len(args), 2):
        hashes, sample = trial(args[i], args[i + 1])
        assert inputs is None or hashes == inputs
        inputs = hashes
        trials.append(sample)
    print(json.dumps({"sha256": inputs, "trials": trials}, indent=2))


if __name__ == "__main__":
    main()
