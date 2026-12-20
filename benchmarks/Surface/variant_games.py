"""Cook two complete game manifests with a common WebGPU material test palette."""
from pathlib import Path
import argparse
import json
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def cook(directory, game):
    project = ROOT / "games" / game / "game.toml"
    modules = tomllib.loads(project.read_text())["engine"]["modules"]
    # Preserve the game dependencies. Highline normally requests no texture
    # arrays. Beacon Pier already uses the full set, testing the no-saving case.
    selected = sorted(set(modules) | {"profiling", "webgpu", "textures"})
    folder = directory.resolve() / game
    folder.mkdir(parents=True)
    for name in ("before", "after"):
        options = ["--fixed-level"] if name == "after" else []
        report = folder / (name + ".json")
        sdk = folder / (name + ".mjs")
        subprocess.run([sys.executable, "build.py", "--game", project, "--modules", ",".join(selected),
                        "--compact", "--small", "--sdk-only", "--sdk", sdk, "--report", report,
                        *options], cwd=ROOT, check=True)
        data = json.loads(report.read_bytes())
        if (data["webgpu_unsupported"] or data["sdk_bytes"] != sdk.stat().st_size
                or not set(modules).issubset(data["modules"])):
            raise ValueError(f"{game} lost a declared module")
        expected = [3] if game == "highline" else list(range(7))
        if name == "after" and data["fixed_level"]["texture_layers"] != expected:
            raise ValueError(f"Check the updated palette in {game}")
        expected_files = 16 if game == "pier" else (2 if name == "after" else 14)
        if data["webp_layers"] != expected_files:
            raise ValueError(f"Unexpected image count in {game}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    opt = parser.parse_args()
    for title in ("highline", "pier"):
        cook(opt.directory, title)
