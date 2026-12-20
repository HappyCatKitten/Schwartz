"""Meter pre-presentation RGB codes and test fixed exposure hypotheses using counts alone."""
import argparse
import json
from pathlib import Path

import numpy as np

from still_errors import COEFFICIENTS, NAMES, read_png, require


HERE = Path(__file__).resolve().parent
BLOCK = 8


def decode(c):
    """Standard sRGB opto-electronic transfer inverted, normalised input in [0,1]."""
    c = np.asarray(c, np.float64)
    return np.where(c <= .04045, c/12.92, ((c+.055)/1.055)**2.4)


def encode(linear):
    c = np.clip(np.asarray(linear, np.float64), 0., 1.)
    return np.where(c <= .0031308, 12.92*c, 1.055*c**(1/2.4)-.055)


CODES = np.arange(256)
LINEAR = decode(CODES/255)
Y_WEIGHTS = np.array(COEFFICIENTS)


def meter(rgb, block=BLOCK):
    """Average linear RGB in fixed, non-overlapping blocks, bounded to 80 source rows at a time."""
    h, w, channels = rgb.shape
    require(h % block == 0 and w % block == 0 and channels == 3, "Expected whole RGB blocks")
    out = np.empty((h//block, w//block, 3), np.float64)
    for first in range(0, h//block, 10):
        part = LINEAR[rgb[first*block:(first+10)*block]]
        out[first:first+10] = part.reshape(-1, block, w//block, block, 3).mean(axis=(1, 3))
    return out.reshape(-1, 3)


def interior(a, b):
    # Averaging a constant block can leave a one-ULP difference at a code boundary.
    return (np.minimum(a, b) >= LINEAR[16]-1e-12) & (np.maximum(a, b) <= LINEAR[239]+1e-12)


def paired_bias(ue, sc):
    """Positive EV means brighter Schwartz output. Restrict only the meter to interior signals."""
    left, right = meter(ue), meter(sc)
    y1, y2 = left @ Y_WEIGHTS, right @ Y_WEIGHTS
    valid = interior(y1, y2)
    require(valid.any(), "No measurable interior luminance blocks")
    q = np.quantile(np.log2(y2[valid]/y1[valid]), [.1, .5, .9])
    primary, samples = [], []
    for a, b in zip(left.T, right.T):
        ok = valid & interior(a, b)
        require(ok.any(), "No measurable interior channel blocks")
        primary.append(float(np.median(np.log2(b[ok]/a[ok]))))
        samples.append(int(ok.sum()))
    return dict(blocks=len(y1), validY=int(valid.sum()), validRGB=samples,
                yEVP10P50P90=q.tolist(), rgbMedianEV=primary)


def joint(ue, sc):
    """For each channel, histogram of ordered UE rows and Schwartz columns. No spatial output."""
    require(ue.shape == sc.shape and ue.dtype == sc.dtype == np.uint8, "Unpaired RGB8")
    result = []
    for k in range(3):
        pair = ue[..., k].astype(np.uint16)*256 + sc[..., k]
        result.append(np.bincount(pair.ravel(), minlength=65536).reshape(256, 256))
    return np.stack(result).astype(np.int32)


def score(hist, ev):
    """Score one fixed hypothetical scale using the joint code counts. Never transform a frame."""
    ev = np.broadcast_to(np.asarray(ev, np.float64), (3,))
    predicted = np.rint(255*encode(LINEAR * np.exp2(ev[:, None])))
    count = int(hist.sum())
    error = np.abs(predicted[:, None, :] - CODES[:, None])
    mae = float(np.sum(error * hist) / count)
    marginal = hist.sum(axis=1)
    newly_white = (predicted == 255) & (CODES < 255)
    newly_black = (predicted == 0) & (CODES > 0)
    worse = error > np.abs(CODES[None, :] - CODES[:, None])
    return dict(maeRGB=mae, fractionCodesWorse=float(hist[worse].sum()/count),
                extraWhiteCodes=int(marginal[newly_white].sum()),
                extraBlackCodes=int(marginal[newly_black].sum()))


def endpoints(rgb):
    hit = {}
    for edge, value in (("black", 0), ("white", 255)):
        mask = rgb == value
        hit[edge] = dict(codesRGB=mask.sum(axis=(0, 1)).tolist(),
                         allChannels=int(mask.all(axis=2).sum()), anyChannel=int(mask.any(axis=2).sum()))
    return hit


def measure(path_ue, path_sc, expected_ue, expected_sc):
    ue, a = read_png(path_ue)
    sc, b = read_png(path_sc)
    require(a["rgbaHash"] == expected_ue or expected_ue is None, "UE capture differs from reference")
    require(b["rgbaHash"] == expected_sc, "Schwartz capture differs from reference")
    a.update(endpoints(ue))
    b.update(endpoints(sc))
    h = joint(ue, sc)
    data = dict(UE=a, Schwartz=b, pixels=ue.shape[0]*ue.shape[1], meter=paired_bias(ue, sc),
                signedRGB=(sc.mean(axis=(0, 1))-ue.mean(axis=(0, 1))).tolist(),
                rawMAE=score(h, 0)["maeRGB"])
    return data, h


def sensitivity(views, counts, anchor):
    meter_data = views[anchor]["meter"]
    stops = -meter_data["yEVP10P50P90"][1]
    per_channel = -np.asarray(meter_data["rgbMedianEV"])
    trials = {}
    for method, ev in (("singleGain", stops), ("independentRGB", per_channel)):
        probes = {}
        for name, hist in counts.items():
            probe = score(hist, ev)
            probe["changeFromRawMAE"] = probe["maeRGB"] - views[name]["rawMAE"]
            probes[name] = probe
        trials[method] = dict(stops=np.asarray(ev).tolist(), hypothetical=probes)
    return trials


def reference_curve():
    codes = [0, 1, 10, 11, 16, 64, 118, 128, 188, 235, 239, 254, 255]
    require(np.array_equal(np.rint(encode(LINEAR)*255), CODES), "sRGB round trip failed")
    return dict(codes=codes, linear=LINEAR[codes].tolist(), grey18Code=int(round(float(encode(.18))*255)),
                yWeights=Y_WEIGHTS.tolist(), roundTripCodes=256)


def measurements(opts):
    views, counts = {}, {}
    stills = json.loads((opts.reports/"still-errors.json").read_text())["views"]
    for title in NAMES:
        name = title.lower()
        record = stills[name]
        views[name], counts[name] = measure(
            opts.stills/f"UE {title}.png", opts.stills/f"Schwartz {title}.png",
            record["UE"]["rgbaHash"], record["Schwartz"]["rgbaHash"])
    pins = json.loads(opts.pin.read_text())["views"] if opts.pin else None
    for route, frame, filename in opts.pair:
        require(route in views and route in ("street", "bridge"), "Unknown route")
        stamp = int(frame)
        key = f"{route}-{stamp:04d}"
        require(0 <= stamp < 1200 and key not in views, "Invalid or duplicate frame")
        replay = json.loads((opts.reports/f"{route}-replay.json").read_text())
        captures = {c["frame"]: c["sha256"] for c in replay["captures"]}
        require(replay["meta"]["name"] == route and replay["meta"]["fps"] == 60 and
                stamp in captures, "Missing browser capture stamp")
        browser = opts.browser/route/f"frame-{stamp:04d}.png"
        require(pins is None or key in pins, "Unknown pinned motion pair")
        expected = pins[key]["UE"]["rgbaHash"] if pins is not None else None
        views[key], counts[key] = measure(Path(filename), browser, expected, captures[stamp])
        ev = views[key]["meter"]["yEVP10P50P90"][1]
        views[key].update(frame=stamp, route=route, seconds=stamp/60,
                          deltaEVFromStill=ev-views[route]["meter"]["yEVP10P50P90"][1])
    require(pins is None or views.keys() == pins.keys(), "Incomplete pinned motion set")
    tests = {k: sensitivity(views, counts, k) for k in ("street", "bridge", "street-0510") if k in views}
    return dict(schema=1, scope="Display-code diagnostic. Nominal sRGB transfer, no hardware profile. "
                "Positive EV is brighter Schwartz. Hypotheses use count tables only. "
                "Moving UE frame labels come from the supplied capture list.",
                reference=reference_curve(), block=BLOCK, interiorCodeBounds=[16, 239],
                views=views, sensitivityByAnchor=tests)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stills", type=Path)
    parser.add_argument("--reports", type=Path, default=HERE)
    parser.add_argument("--browser", type=Path, help="Motion capture root with a subdirectory per route")
    parser.add_argument("--pin", type=Path, help="Check all UE motion hashes against a prior colour report")
    parser.add_argument("--pair", nargs=3, metavar=("ROUTE", "FRAME", "UE_PNG"), action="append",
                        default=[], help="Repeat with a confirmed route timestamp and UE image")
    args = parser.parse_args()
    require(not args.pair or args.browser, "Moving pairs need --browser")
    print(json.dumps(measurements(args), indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
