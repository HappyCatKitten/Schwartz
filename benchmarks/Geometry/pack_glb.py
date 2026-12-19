"""Pack one explicit glTF JSON and matching binary geometry file into a GLB."""
import argparse
import hashlib
import json
from pathlib import Path
import struct


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gltf", type=Path)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    mesh = json.loads(args.gltf.read_bytes())
    buffers = mesh.get("buffers", [])
    if len(buffers) != 1 or not buffers[0].get("uri"):
        parser.error("Expected one external buffer in the glTF file")
    data = args.binary.read_bytes()
    if buffers[0].get("byteLength") != len(data):
        parser.error("The binary size differs from the glTF buffer length")
    # Keep the original JSON order and references to external textures.
    # This experiment reads only the geometry and supplies a plain material.
    del buffers[0]["uri"]
    scene = json.dumps(mesh, separators=(",", ":"), ensure_ascii=False).encode()
    scene += b" " * (-len(scene) % 4)
    data += b"\0" * (-len(data) % 4)
    glb = (
        struct.pack("<4sIII4s", b"glTF", 2, len(scene) + len(data) + 28, len(scene), b"JSON")
        + scene
        + struct.pack("<I4s", len(data), b"BIN\0")
        + data
    )
    with args.output.open("xb") as target:
        target.write(glb)
    print(hashlib.sha256(glb).hexdigest(), args.output)


if __name__ == "__main__":
    main()
