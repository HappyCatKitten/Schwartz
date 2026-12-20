"""Fetch the two CC0 scans used to make street and building materials, at build time only."""

import json
import sys
import time
from hashlib import sha256
from pathlib import Path
from urllib.request import Request, urlopen

# https://polyhaven.com/a/worn_asphalt and https://polyhaven.com/a/concrete_wall_009
SOURCES = ("worn_asphalt", "concrete_wall_009")


def read(url):
    for attempt in range(3):
        try:
            request = Request(
                url,
                headers={
                    "User-Agent": "Schwartz / building a local Crosswind city example"
                },
            )
            with urlopen(request, timeout=30) as f:
                return f.read(4 << 20)
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2**attempt)


def prepare(folder):
    folder.mkdir(exist_ok=True, parents=True)
    for name in SOURCES:
        record = folder / (name + ".json")
        if not record.is_file():
            record.write_bytes(read("https://api.polyhaven.com/files/" + name))
        spec = json.loads(record.read_text())
        for plane in ["Diffuse", "nor_gl", "arm"]:
            file = folder / f"{name}_{plane}.jpg"
            asset = spec[plane]["1k"]["jpg"]
            if not asset["url"].startswith(
                "https://dl.polyhaven.org/file/ph-assets/Textures/"
            ):
                raise ValueError("Unexpected texture location")
            if not file.exists():
                data = read(asset["url"])
                if len(data) != asset["size"] or not data.startswith(b"\xff\xd8"):
                    raise ValueError("Incomplete download for " + file.name)
                file.write_bytes(data)
            print(file.name, sha256(file.read_bytes()).hexdigest())


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
