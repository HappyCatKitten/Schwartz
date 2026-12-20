"""Height-correlated Smith GGX, integrated directly over the projected GGX normal distribution."""
from functools import lru_cache

import numpy as np


@lru_cache(maxsize=32)
def gauss(n):
    x, w = np.polynomial.legendre.leggauss(n)
    return (x+1)*.5, w*.5


def directional(alpha, nv, order=44):
    """Return reflected power for F0=1 and for the Schlick residual.

    The half vector H has polar angle atan(alpha*tan(t)), so D(H) H.z dH
    reduces to sin(2t) dt dphi/(2*pi). Split t where the visible azimuth
    changes from a full circle to an arc. Integrate the positive N.L arc.
    """
    a, v = np.broadcast_arrays(np.asarray(alpha, float), np.asarray(nv, float))
    if np.any((a <= 0) | (a > 1) | (v <= 0) | (v > 1)):
        raise ValueError("Expected alpha and view cosine in (0, 1]")
    mu, wt = gauss(order)
    mu, wt = mu[:, None], wt[:, None]
    result = np.empty((a.size, 2))
    for start in range(0, a.size, 72):
        sl = slice(start, start+72)
        width = a.ravel()[sl, None, None]
        z = v.ravel()[sl, None, None]
        x = np.sqrt((1-z)*(1+z))
        border = z/(1+x)
        full = np.arctan(border/width)
        limit = np.arctan(1/(border*width))
        smith_v = np.hypot(z, width*x)
        power = residual = 0.
        for begin, span in ((0., full), (full, limit-full)):
            angle = begin + span*mu
            slope = width*np.tan(angle)
            cos2 = 1/(1+slope*slope)
            ratio = z*(slope*slope-1)/np.maximum(2*x*slope, 1e-30)
            arc = np.arccos(np.clip(ratio, -1, 1))
            vh_over_nh = z + x*slope*np.cos(arc*mu.T)
            nl = np.maximum(0, 2*cos2*vh_over_nh-z)
            smith_l = np.sqrt(nl*nl*(1-width*width)+width*width)
            # dL=4(V.H)dH. Keep the N.L projection outside the visibility factor.
            jacobian = 2*vh_over_nh*nl / (nl*smith_v + z*smith_l)
            value = jacobian*np.sin(2*angle)*span*arc/np.pi*wt*wt.T
            power += value.sum(axis=(1, 2))
            residual += (value*(1-np.sqrt(cos2)*vh_over_nh)**5).sum(axis=(1, 2))
        result[sl] = np.column_stack((power, residual))
    return result.reshape(a.shape+(2,))


def hemispheric(alpha, order=44):
    """Average over cosine-weighted outgoing directions, using a second quadrature."""
    v, weight = gauss(order)
    d = directional(np.asarray(alpha)[..., None], v, order=order)
    return np.einsum("...ic,i->...c", d, 2*v*weight)


# Fixed out-of-sample points. Azimuth is represented by its cosine.
ROUGHNESS = (.08, .137, .229, .307, .428, .563, .722, .889, 1.)
METALNESS = (0., .25, .5, .75, 1.)
VIEWS = (.023, .048, .128, .267, .52, .794, 1.)
ALBEDO = ((1., 1., 1.), (.946, .573, .221))
LIGHTS = ((1., 0.), (.081, -.97), (.358, .42), (.754, -.12), (None, -1.))
VARIANCE = (0., .010, .16, .36, .91)


def cases():
    rows = []
    for r in ROUGHNESS:
        for m in METALNESS:
            for color in ALBEDO:
                for v in VIEWS:
                    for k, (l, azimuth) in enumerate(LIGHTS):
                        if l is None:
                            l = v
                        for view, light in ((v, l), (l, v)):
                            rows.append([r, m, view, light, *color, azimuth, VARIANCE[k]])
    return np.array(rows)


def terms(r, v, order):
    pairs, inverse = np.unique(np.column_stack((r, v)), axis=0, return_inverse=True)
    return directional(pairs[:, 0]**2, pairs[:, 1], order)[inverse.ravel()]


def expectations(rows, order=68):
    """Unit white incident directional irradiance before N.L, then a unit white sky."""
    r, m, v, l, red, green, blue, phi, variance = rows.T
    albedo = np.column_stack((red, green, blue))
    d = terms(r, v, order)
    light = terms(r, l, order)
    widths, ix = np.unique(r, return_inverse=True)
    average = hemispheric(widths**2, order)[ix]
    f0 = .04+(albedo-.04)*m[:, None]
    f_bar = f0+(1-f0)/21
    e_bar = average[:, :1]
    f_ms = f_bar**2*e_bar/(1-f_bar*(1-e_bar))

    def power(moments):
        energy, edge = moments[:, :1], moments[:, 1:2]
        return f0*energy+(1-f0)*edge+(1-energy)*f_ms

    spec = power(d)
    diffuse = albedo*(1-m[:, None])*(1-spec)
    broad = (diffuse*(1-power(light))/np.maximum(1-power(average), 1e-12)
             + f_ms*(1-d[:, :1])*(1-light[:, :1])/(1-e_bar))/np.pi
    # Compute half-angle and NDF independently of the shader's vector operations.
    vl = v*l + np.sqrt((1-v*v)*(1-l*l))*phi
    vh = np.sqrt(.5+.5*vl)
    nh = np.minimum(1, (v+l)/(2*vh))
    alpha2 = r**4
    distribution = alpha2/(np.pi*(1+(alpha2-1)*nh**2)**2)
    lambda_v = .5*(np.sqrt(1+alpha2*(1/v**2-1))-1)
    lambda_l = .5*(np.sqrt(1+alpha2*(1/l**2-1))-1)
    smith = 1/(1+lambda_v+lambda_l)
    fresnel = f0+(1-f0)*(1-vh[:, None])**5
    direct = fresnel*(distribution*smith/(4*v))[:, None]+broad*l[:, None]
    # The unresolved normal moment is split between two isotropic slope axes.
    normal = np.minimum(1, r**4+variance*.5)**.25
    return np.column_stack((direct, normal, spec, diffuse[:, 0]))


def report(rows, data, expected):
    y = np.asarray(data, dtype=float)
    if y.shape != expected.shape or not np.isfinite(y).all() or y.min() < -1e-6:
        raise ValueError("Nonphysical or missing shader readback")
    error = np.abs(y-expected)
    direct = error[:, :3]/np.maximum(.2, expected[:, :3])
    brdf = y[:, :3]/rows[:, 3:4]
    diff = np.abs(brdf[::2]-brdf[1::2])
    reciprocity = diff/np.maximum(.2, np.maximum(brdf[::2], brdf[1::2]))
    white = np.all(rows[:, 4:7] == 1, axis=1) & np.isin(rows[:, 1], (0, 1))
    white_error = abs(y[white, 4]+y[white, 7]-1)
    # A perfect conductor must expose no diffuse term at any angle.
    conductor = y[rows[:, 1] == 1, 7]

    def metrics(values):
        return dict(peak=float(values.max()), mean=float(values.mean()))

    scores = dict(directScaled=metrics(direct), reciprocity=metrics(reciprocity),
                  reflected=metrics(error[:, 4:7]), diffuse=metrics(error[:, 7]),
                  normal=metrics(error[:, 3]), whiteSky=metrics(white_error),
                  metallicDiffuse=metrics(abs(conductor)))
    worst = np.unravel_index(direct.argmax(), direct.shape)[0]
    return dict(samples=len(rows), scores=scores, worstDirect=rows[worst].tolist(),
                passed=all(v["peak"] <= LIMITS[key] for key, v in scores.items()))


LIMITS = dict(directScaled=.012, reciprocity=.001, reflected=.0025, diffuse=.0025, normal=.0003,
              whiteSky=.000005, metallicDiffuse=.000001)


def main():
    import argparse
    import json
    from pathlib import Path
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--readback", type=Path, help="Directory of two raw float32 readbacks")
    p.add_argument("--baseline", action="store_true", help="Report historical errors without gating")
    args = p.parse_args()
    rows = cases()
    if args.readback is None:
        print(json.dumps(rows.tolist(), separators=(",", ":"), allow_nan=False))
        return
    expected = expectations(rows)
    results, arrays = {}, []
    for api in ("webgl", "webgpu"):
        y = np.fromfile(args.readback/(api+".f32"), "<f4").reshape(-1, 8)
        arrays.append(y.astype(float))
        results[api] = report(rows, y, expected)
    diff = np.abs(arrays[0]-arrays[1])/np.maximum(.2, expected)
    result = dict(schema=1, baseline=args.baseline, limits=LIMITS, backends=results,
                  peakBackendDifference=float(diff.max()), backendTolerance=.001)
    result["passed"] = bool(diff.max() <= .001 and all(r["passed"] for r in results.values()))
    print(json.dumps(result, indent=2, allow_nan=False))
    if not result["passed"] and not args.baseline:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
