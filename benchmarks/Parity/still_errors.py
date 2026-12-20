"""Score original packaged UE and Schwartz output PNGs, keeping geometry and repeat controls separate."""
import argparse
import gzip
from hashlib import sha256
import json
from pathlib import Path

import numpy as np
from PIL import Image


SIZE = (1920, 1080)
NAMES = ("Street", "Bridge")
TILE = 120
COEFFICIENTS = (.2126, .7152, .0722)
# Diagnostic regions selected on this development pair. Coordinates are half-open.
REGIONS = {
    "Street": {
        "leftBlueWindows": [365, 285, 470, 450], "leftGreenPanels": [490, 444, 605, 530],
        "rightLightBars": [1200, 245, 1375, 538], "distantTower": [952, 118, 1045, 193],
        "frontPaving": [50, 1000, 325, 1080], "road": [550, 895, 735, 946],
    },
    "Bridge": {
        "upperRightWindows": [1612, 128, 1800, 222], "leftPanel": [110, 742, 255, 900],
        "centrePanels": [749, 274, 1044, 420], "roadInShade": [654, 858, 866, 977],
        "lowerRightShadow": [1210, 976, 1350, 1064], "rightCanopy": [1545, 542, 1760, 584],
    }
}
# Same fixed scales in both views. The source images are never colour-adjusted.
RAMPS = {
    "rgb": [(0, "080c16"), (8, "213765"), (24, "0498b0"), (48, "f3c943"),
            (96, "f24a33"), (255, "ffffff")],
    "luma": [(-255, "c4ffff"), (-96, "12b4fb"), (-24, "20528f"), (0, "0a0c11"),
             (24, "843b21"), (96, "ff8a24"), (255, "fff4d7")],
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read_png(path, size=SIZE):
    with path.open("rb") as source:
        header = source.read(26)
    with Image.open(path) as im:
        require(im.format == "PNG" and im.size == size and im.mode in ("RGB", "RGBA") and
                header[24] == 8 and not im.is_animated,
                f"Expected an RGB(A) PNG at {size} for {path.name}")
        require(not im.info.get("icc_profile") and "gamma" not in im.info,
                f"Inspect the colour profile before comparing {path.name}")
        require("transparency" not in im.info and
                (im.mode == "RGB" or im.getextrema()[3] == (255, 255)), "Expected opaque pixels")
        rgba = np.asarray(im.convert("RGBA"))
        return rgba[..., :3].copy(), dict(file=path.name, pngHash=sha256(path.read_bytes()).hexdigest(),
                                         rgbaHash=sha256(rgba).hexdigest())


def y_code(rgb):
    return rgb @ np.asarray(COEFFICIENTS, np.float32)


def calibration(rgb):
    """Report display-referred endpoints. Linear Y assumes standard sRGB for both untagged PNGs."""
    c = np.arange(256, dtype=np.float64) / 255
    linear = np.where(c <= .04045, c/12.92, ((c+.055)/1.055)**2.4)
    hist = np.stack([np.bincount(rgb[..., k].ravel(), minlength=256) for k in range(3)])
    mean_rgb = hist @ np.arange(256) / rgb.shape[0] / rgb.shape[1]
    mean_linear = hist @ linear / rgb.shape[0] / rgb.shape[1]
    return dict(meanRGB=mean_rgb.tolist(), blackCodesRGB=hist[:, 0].tolist(),
                whiteCodesRGB=hist[:, -1].tolist(),
                yCodeP01P50P99=np.quantile(y_code(rgb), [.01, .5, .99]).tolist(),
                meanDisplayYIfSRGB=float(mean_linear @ COEFFICIENTS))


def rgb_sum(delta):
    return np.abs(delta).sum(axis=-1, dtype=np.int16)


def summary(delta, error):
    """RGB code differences, signed target minus reference, absolute per pixel then averaged."""
    count = error.size
    if not count:
        return dict(pixels=0)
    signed = delta.reshape(-1, 3).mean(axis=0)
    med, p95 = np.quantile(error, [.50, .95]) / 3
    return dict(pixels=count, maeRGB=float(error.mean()/3), median=float(med), p95=float(p95),
                signedRGB=signed.tolist(), signedYCode=float(signed @ COEFFICIENTS))


def full(delta, error, block=8):
    result = summary(delta, error)
    result["changedPixels"] = int(np.count_nonzero(error))
    mse = np.einsum("ijk,ijk->", delta, delta, dtype=np.float64) / delta.size
    h, w = error.shape
    require(h % block == 0 and w % block == 0, "Invalid block grid")
    means = delta.reshape(h//block, block, w//block, block, 3).mean(axis=(1, 3))
    result.update(rmse=float(np.sqrt(mse)), psnrDb=float(10*np.log10(255**2/mse)) if mse else None,
                  blockMeanEnergyFraction=float(np.mean(means**2)/mse) if mse else None)
    return result


def region(delta, error, rect, ids=None, actors=None):
    x, y, x1, y1 = rect
    h, w = error.shape
    require(0 <= x < x1 <= w and 0 <= y < y1 <= h, "Region outside image")
    window = np.s_[y:y1, x:x1]
    result = summary(delta[window], error[window])
    result["xyxy"] = rect
    if ids is not None:
        counts = np.bincount(ids[window].ravel())
        actor = int(np.argmax(counts))
        result.update(dominantActor=actor, dominantPixels=int(counts[actor]))
        if actors and actor:
            result.update(label=actors[actor-1][1], material=actors[actor-1][3])
    return result


def worst_tiles(delta, error, ids=None, actors=None, tile=TILE, limit=8):
    h, w = error.shape
    sums = error.reshape(h//tile, tile, w//tile, tile).sum(axis=(1, 3))
    indices = np.argsort(-sums.ravel(), kind="stable")[:limit]
    return [region(delta, error, [x*tile, y*tile, (x+1)*tile, (y+1)*tile], ids, actors)
            for i in indices for y, x in [divmod(int(i), w//tile)]]


def write_maps(dest, name, delta, error):
    dest.mkdir(exist_ok=True, parents=True)
    for mode, keys in RAMPS.items():
        anchors = np.array([k for k, _ in keys])
        rgb = np.array([list(bytes.fromhex(c)) for _, c in keys])
        samples = np.arange(766)/3 if mode == "rgb" else np.arange(-255, 256)
        lut = np.stack([np.interp(samples, anchors, channel) for channel in rgb.T], axis=1)
        idx = error if mode == "rgb" else np.rint(y_code(delta)).astype(np.int16)+255
        data = np.rint(lut).astype(np.uint8)[idx]
        Image.fromarray(data).save(dest/f"{name.lower()}-{mode}-error.png")


def actor_ids(path, digest):
    """Stream through the original diagnostic planes to validate all bytes at bounded memory."""
    count = SIZE[0]*SIZE[1]
    ids = np.empty(count, np.uint16)
    total = 0
    check = sha256()
    with gzip.open(path, "rb") as f:
        for i in range(4):
            for start in range(0, count, 65536):
                block = f.read(min(count-start, 65536)*4)
                require(len(block) == min(count-start, 65536)*4, "Short G-buffer plane")
                total += len(block)
                check.update(block)
                if i == 2:
                    ids[start:start+len(block)//4] = np.frombuffer(block, "<u2")[::2]
        require(not f.read(1) and total == 16*count and check.hexdigest() == digest,
                "G-buffer digest or length changed")
    return ids.reshape(SIZE[1], SIZE[0])


def coverage(mask, delta, error):
    """Labels match compare_buffers.previews. Both-sky, matched and missed form a partition."""
    require(mask.shape == delta.shape, "Geometry mask shape mismatch")
    remaining = np.ones(error.shape, bool)
    result = {}
    total = int(error.sum())
    for label, colour in [("skyBoth", [0, 0, 0]), ("coincident", [32, 44, 58]),
                          ("depthMiss", [255, 194, 59]), ("schwartzOnly", [255, 55, 85]),
                          ("unrealOnly", [0, 205, 255])]:
        valid = np.all(mask == np.array(colour, np.uint8), axis=-1)
        remaining &= ~valid
        e = error[valid]
        result[label] = summary(delta[valid], e)
        result[label]["fractionOfError"] = float(e.sum()/total) if total else None
    require(not remaining.any(), "Unrecognised geometry mask")
    return result


def materials(ids, error, actors, limit=8):
    """Rank by aggregate RGB difference. Sky is included in the denominator only."""
    counts = np.bincount(ids.ravel())
    sums = np.bincount(ids.ravel(), weights=error.ravel())
    groups = {}
    for actor in np.flatnonzero(counts[1:]) + 1:
        name = actors[actor-1][3]
        entry = groups.setdefault(name, [0, 0])
        entry[0] += int(counts[actor])
        entry[1] += int(sums[actor])
    total = int(error.sum())
    ordered = sorted(groups.items(), key=lambda item: -item[1][1])[:limit]
    return [dict(material=name, pixels=pixels, maeRGB=value/(3*pixels),
                 fractionOfError=value/total if total else None) for name, (pixels, value) in ordered]


def repeat_png(folder, repeats, filename, reference):
    if not repeats or not (repeats / filename).is_file():
        return None
    path = repeats / filename
    require(not path.samefile(folder/filename), "An independent repeat file is required")
    target, info = read_png(path)
    delta = np.subtract(target, reference, dtype=np.int16)
    return dict(image=info, measurements=full(delta, rgb_sum(delta)))


def analyse(name, opts, geometry, actors):
    key = name.lower()
    ref, ue = read_png(opts.images / f"UE {name}.png")
    target, sc = read_png(opts.images / f"Schwartz {name}.png")
    ue.update(calibration(ref))
    sc.update(calibration(target))
    repeat = {"UE": repeat_png(opts.images, opts.repeat, ue["file"], ref),
              "Schwartz": repeat_png(opts.images, opts.repeat, sc["file"], target)}
    delta = np.subtract(target, ref, dtype=np.int16)
    error = rgb_sum(delta)
    result = dict(UE=ue, Schwartz=sc, repeats=repeat, full=full(delta, error))
    ids = None
    if opts.buffers:
        frame = json.loads((opts.buffers/f"{key}.json").read_text())
        require(frame["name"] == key and frame["taa"] and frame["hashes"]["rgba"] == sc["rgbaHash"],
                "Schwartz output digest mismatch")
        if "repeat" in frame:
            result["schwartzResetRepeat"] = dict(sha256=frame["repeat"]["rgba"],
                                                identical=frame["repeat"]["rgba"] == sc["rgbaHash"])
        stable = geometry["views"][key]["stable"]
        require(stable["indexHash"] == frame["indexHash"], "Different Schwartz entry pages")
        ids = actor_ids(opts.buffers/"stable"/f"{key}-planes.gz", stable["planesHash"])
        if actors is not None:
            require(ids.max() <= len(actors), "Unknown actor ID")
            result["materialsByTotalError"] = materials(ids, error, actors)
        mask, metadata = read_png(opts.buffers/"compare"/f"{key}-coverage.png")
        result["coverageHash"] = metadata["pngHash"]
        result["geometry"] = coverage(mask, delta, error)
        for label, part in result["geometry"].items():
            expected = stable["coverage"]["sharedDepthMiss" if label == "depthMiss" else label]
            require(part["pixels"] == expected, "Mask does not match the stable reference")
    result["worstTiles"] = worst_tiles(delta, error, ids, actors)
    result["regions"] = {k: region(delta, error, rect, ids, actors)
                         for k, rect in REGIONS[name].items()}
    if opts.heatmaps:
        write_maps(opts.heatmaps, name, delta, error)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("images", type=Path, help="Four pre-presentation 1080p PNG captures")
    parser.add_argument("--repeat", type=Path, help="Optional same-named independent repeat PNGs")
    parser.add_argument("--heatmaps", type=Path)
    parser.add_argument("--buffers", type=Path, help="WebGPU capture root including stable/ and compare/")
    parser.add_argument("--actors", type=Path, help="Optional cooked actors.json for region labels")
    parser.add_argument("--static-report", type=Path, default=Path(__file__).with_name("lower-comparison-static.json"))
    opts = parser.parse_args()
    require(not opts.actors or opts.buffers, "Actors require stable buffers")
    require(not opts.repeat or opts.repeat.is_dir(), "Expected an independent repeat directory")
    geometry = json.loads(opts.static_report.read_text()) if opts.buffers else None
    actors = None
    if opts.actors:
        data = opts.actors.read_bytes()
        require(sha256(data).hexdigest() == geometry["actorsHash"], "Different actor table")
        actors = json.loads(data)
    views = {name.lower(): analyse(name, opts, geometry, actors) for name in NAMES}
    if opts.repeat:
        require(any(any(view["repeats"].values()) for view in views.values()), "No repeat images found")
    result = dict(schema=1, size=SIZE, units="8-bit RGB codes, signed Schwartz minus UE",
                  scope="Original game frames before presentation. Geometry masks use separate stable "
                        "diagnostics. Missing independent repeat measurements are null.",
                  tileSize=TILE, blockSize=8, ramps=RAMPS, views=views)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
