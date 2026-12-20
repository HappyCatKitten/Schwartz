"""Deterministic camera and practical lamp for the two Lower Sector traversals."""
import argparse
import json
import math
from bisect import bisect_right

FPS = 60
FRAMES = 20 * FPS
LAMP = (-10.43, 0.88, -5.95)
FOV = 56.57575641747414
STREET = (-17.48269899789823, 0.7001847675241559, -21.144617456032005,
          2.6005406727027016, 0.26529004432567355, FOV)
BRIDGE = (-14.233926743494065, 14.064498788998051, 30.653196710699348,
          0.4468050041320635, -0.22689281024884367, FOV)


# Frame, eye in metres, unwrapped yaw and pitch in degrees. Y points up.
# One spline per shot. There is deliberately no motion across an edit.
def first(camera):
    return (0, *camera[:3], math.degrees(camera[3]), math.degrees(camera[4]))


_SHOTS = {
    "street": (
        (
            first(STREET),
            (54, -15.1, 0.93, -20.14, 147, 11),
            (130, -11.2, 1.22, -19.86, 159, 6),
            (208, -6.99, 1.04, -19.91, 177, 6),
            (261, -5.92, 1.79, -18.51, 192, 4),
            (311, -5.94, 1.84, -15.24, 204, 3),
            (371, -6.95, 1.07, -11.48, 212, 4),
            (444, -9.12, 0.58, -8.97, 207, 10),
            (512, -11.40, 0.77, -8.35, 162, 8),
            (560, -13.09, 1.43, -8.12, 132, 4),
            (624, -14.35, 1.86, -6.02, 109, 1),
            (719, -14.34, 1.23, -1.99, 133, 9),
        ),
        (
            (720, 1.32, 1.05, -8.89, 198, 16),
            (765, -1.93, 1.75, -6.33, 161, 17),
            (786, -2.50, 1.94, -4.81, 148, 14),
            (859, -2.13, 1.42, 0.30, 136, 6),
            (920, -1.84, 0.86, 4.77, 116, 5),
            (978, -2.18, 1.36, 8.53, 84, 8),
            (1030, -3.58, 1.85, 8.26, 105, 11),
            (1080, -4.72, 2.16, 5.2, 130, 9),
            (1140, -6.05, 2.42, -5.3, 154, 7),
            (1199, -6.78, 3.42, -17.25, 173, 8),
        ),
    ),
    "bridge": (
        (
            first(BRIDGE),
            (113, -10.51, 12.8, 28.34, 20, -18),
            (243, -6.48, 9.71, 23.63, -3, -23),
            (340, -5.48, 6.05, 18.17, -22, -16),
            (445, -6.35, 2.59, 12.06, -24, -4),
            (533, -7.32, 1.18, 6.85, -20, 6),
            (599, -7.83, 1.58, 2.2, -15, 8),
        ),
        (
            (600, -15.15, 2.17, -8.67, 106, -7),
            (699, -13.95, 1.27, -10.43, 128, 5),
            (781, -11.94, 0.62, -10.45, 154, 8),
            (864, -8.47, 0.59, -9.61, 190, 11),
            (956, -6.00, 1.52, -7.10, 232, 9),
            (1042, -5.62, 2.46, -2.77, 272, 8),
            (1136, -6.46, 3.39, 3.31, 300, 6),
            (1199, -6.74, 3.92, 9.64, 336, 6),
        ),
    ),
}
_LIGHT = {"street": (431, 589), "bridge": (734, 920)}


def spline(frame, keys):
    """Cubic Hermite interpolation with time-aware central derivatives."""
    i = max(0, min(len(keys) - 2, bisect_right([k[0] for k in keys], frame) - 1))
    a, b = keys[i], keys[i + 1]
    prev, after = keys[max(0, i - 1)], keys[min(len(keys) - 1, i + 2)]
    dt = b[0] - a[0]
    t = (frame - a[0]) / dt
    fade = t * t * (3 - 2 * t)
    left = dt * t * (1 - t)**2 / (b[0] - prev[0])
    right = dt * t * t * (t - 1) / (after[0] - a[0])
    return [
        (1 - fade) * u + fade * v + left * (v - p) + right * (q - u)
        for p, u, v, q in zip(prev[1:], a[1:], b[1:], after[1:])
    ]


def sample(frame: int, route="street"):
    if route not in _SHOTS:
        raise ValueError("Unknown route")
    if type(frame) is not int or not 0 <= frame < FRAMES:
        raise ValueError("Expected an integer frame from 0 to 1199")
    shots = _SHOTS[route]
    shot = shots[frame >= shots[1][0][0]]
    x, y, z, yaw, pitch = spline(frame, shot)
    start, stop = _LIGHT[route]
    camera = [x, y, z, math.radians(yaw), math.radians(pitch), FOV]
    if frame == 0:
        camera = list(STREET if route == "street" else BRIDGE)
    return dict(camera=camera, light=float(start <= frame < stop), cut=frame == shot[0][0])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("route", choices=_SHOTS)
    args = parser.parse_args()
    print(json.dumps(dict(route=args.route, fps=FPS, lamp=LAMP, frames=[
        sample(i, args.route) for i in range(FRAMES)
    ]), separators=(",", ":"), allow_nan=False))
