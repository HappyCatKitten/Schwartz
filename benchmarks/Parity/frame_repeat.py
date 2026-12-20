"""Audit pre-encode motion frames against a separate sequence of PNG controls."""
import hashlib
from io import BytesIO

import numpy as np
from PIL import Image


def read(source):
    with Image.open(source) as image:
        if image.format != "PNG" or image.size != (1920, 1080):
            raise ValueError("Expected a 1080p PNG")
        return np.asarray(image.convert("RGB"))


class Reference:
    def __init__(self, path, first, stop):
        self.first = first
        self.stop = stop
        self.refs = {}
        for file in sorted(path.glob("*.png")):
            if file.stem.isdigit() and first <= int(file.stem) < stop:
                i = int(file.stem)
                if i in self.refs:
                    raise ValueError("Duplicate reference frame")
                self.refs[i] = file
        if not self.refs:
            raise ValueError("Expected reference images named by frame number")
        self.frames = {i: {"frame": i, "neighbors": {}} for i in self.refs}

    def __call__(self, relative, png):
        index = relative + self.first
        if not any(abs(index - n) <= 1 for n in self.refs):
            return
        frame = read(BytesIO(png))
        for n in range(index-1, index+2):
            if n not in self.refs:
                continue
            original = read(self.refs[n])
            pixel = np.abs(np.subtract(frame, original, dtype=np.int16))
            row = self.frames[n]
            error = float(pixel.mean())
            if index != n:
                row["neighbors"][str(index)] = error
                continue
            row.update(rgbMAE=error, maxChannelError=int(pixel.max()),
                       changedPixels=int((pixel.max(axis=-1)>0).sum()),
                       referenceRGB=hashlib.sha256(original).hexdigest(),
                       actualRGB=hashlib.sha256(frame).hexdigest())

    def report(self):
        for index, row in self.frames.items():
            n = int(index > self.first) + int(index+1 < self.stop)
            if "rgbMAE" not in row or len(row["neighbors"]) != n:
                raise RuntimeError("Capture ended before the reference check")
        return dict(schema=1, units="RGB codes out of 255", samples=[self.frames[i] for i in sorted(self.frames)])
