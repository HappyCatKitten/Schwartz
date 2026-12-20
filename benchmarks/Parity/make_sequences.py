"""Generate Level Sequences for the two tests inside an isolated copy of MA_Mod03."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import tempfile
from unittest.mock import patch

from inspect_level import HERE, MAP, staged, ue
import route

LEAD = 90
TAIL = 30
NAMES = ("street", "bridge")


def project(camera, aspect=16/9):
    x, y, z, yaw, pitch, vfov = camera
    hfov = math.degrees(2 * math.atan(aspect * math.tan(math.radians(vfov) / 2)))
    return [100*x, 100*z, 100*y, 0, math.degrees(pitch), math.degrees(yaw)-90, hfov]


def track(name):
    samples = [route.sample(i, name) for i in range(route.FRAMES)]
    lamp = [100 * route.LAMP[i] for i in (0, 2, 1)]
    return dict(name=name.title(), fps=route.FPS, lead=LEAD, tail=TAIL, lamp=lamp,
                frames=[dict(pose=project(s["camera"]), cd=s["light"] * .055, cut=s["cut"])
                        for s in samples])


def generate(project, output):
    if output.exists() or output.is_symlink():
        raise ValueError("Choose a fresh destination outside the original project")
    if output.resolve().is_relative_to(project.resolve()):
        raise ValueError("Do not write inside the source project")
    editor = ue._editor(project.resolve())
    if not editor:
        raise ValueError("Set UE_EDITOR to the absolute path of UnrealEditor-Cmd")
    with tempfile.TemporaryDirectory(prefix="sequence-") as work:
        root = Path(work).resolve()
        src = staged(project.resolve(), root, sequence=True)
        dest = root / "results"
        dest.mkdir()
        tracks = json.dumps([track(name) for name in NAMES], allow_nan=False)
        (dest / "tracks.json").write_text(tracks)
        with patch.object(ue, "SCRIPT", HERE / "ue_sequence.py"):
            ue._run_editor(editor, src, MAP, dest)
        result = json.loads((dest / "scene.json").read_text())
        result["inputSha256"] = hashlib.sha256(tracks.encode()).hexdigest()
        parity = root / "Content/Parity"
        for name in NAMES:
            for suffix in (".umap", "Run.uasset"):
                if not (parity / (name.title() + suffix)).is_file():
                    raise RuntimeError(f"Missing generated package for {name}")
            reference = ("/Game/Parity/" + name.title() + "Run").encode()
            if reference not in (parity / (name.title()+".umap")).read_bytes():
                raise RuntimeError("Missing sequence reference in " + name)
        output.parent.mkdir(exist_ok=True, parents=True)
        shutil.copytree(parity, output)
        print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path, help="Local trusted project directory")
    parser.add_argument("--out", type=Path, required=True, help="Cook staging Content/Parity")
    opt = parser.parse_args()
    generate(opt.project, opt.out)
