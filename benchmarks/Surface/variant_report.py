"""Combine reproducible build metadata with paired hardware reports."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path


def pair(folder):
    run = json.loads((folder / "capture.json").read_bytes())
    for name in ("before", "after"):
        sdk = (folder / (name + ".mjs")).read_bytes()
        manifest = json.loads((folder / (name + ".json")).read_bytes())
        manifest["gzip6Bytes"] = len(gzip.compress(sdk, compresslevel=6, mtime=0))
        run[name] = manifest
        for api in ("webgpu", "webgl2"):
            sample = run[api][name]
            if (sample["sdkSHA256"] != hashlib.sha256(sdk).hexdigest()
                    or sample["sdkBytes"] != len(sdk) or manifest["sdk_bytes"] != len(sdk)):
                raise ValueError(f"{folder} has an outdated SDK")
            frame = (folder / "images" / f"{api}-{name}.png").read_bytes()
            if sample["pngSha256"] != hashlib.sha256(frame).hexdigest():
                raise ValueError(f"{folder} has an outdated capture")
            if api == "webgpu" and sample["warm"]["newPipelines"]:
                raise ValueError("Unexpected warm pipeline")
    for api in ("webgpu", "webgl2"):
        a, b = [run[api][name] for name in ("before", "after")]
        if (a["hashes"], a["pngSha256"]) != (b["hashes"], b["pngSha256"]):
            raise ValueError(f"{folder} has mismatched output")
    return run


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    opt = cli.parse_args()
    output = {"schema": 1}
    for case in ("dynamo", "sparse", "highline", "pier"):
        output[case] = pair(opt.directory / case)
    if output["pier"]["webgpu"]["before"]["sdkSHA256"] != output["pier"]["webgpu"]["after"]["sdkSHA256"]:
        raise ValueError("Unexpected changes in a full-palette level")
    print(json.dumps(output, indent=2))
