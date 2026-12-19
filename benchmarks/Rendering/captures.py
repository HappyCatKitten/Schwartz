"""Lossless RGB8 PNG encoding for the bench's optional P6 framebuffer dumps."""
from pathlib import Path
from struct import pack
from zlib import compress, crc32


def chunk(name, value):
    data = name + value
    return pack(">I", len(value)) + data + pack(">I", crc32(data))


def encode(path):
    magic, dimensions, peak, data = path.read_bytes().split(b"\n", 3)
    w, h = map(int, dimensions.split())
    if (magic, peak, len(data)) != (b"P6", b"255", w * h * 3):
        raise ValueError(f"{path.name} has an unexpected framebuffer format")
    # Row type 0 stores unfiltered bytes. No resizing or colour adjustments.
    scanlines = b"".join(b"\0" + data[i:i+3*w] for i in range(0, len(data), 3*w))
    header = pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    encoded = (
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
        + chunk(b"IDAT", compress(scanlines, 6)) + chunk(b"IEND", b"")
    )
    with path.with_suffix(".png").open("xb") as target:
        target.write(encoded)


if __name__ == "__main__":
    import sys
    for name in sys.argv[1:]:
        encode(Path(name))
