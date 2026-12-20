"""Independent furnace checks against the actual GLSL and WGSL coefficients."""
import json
from pathlib import Path
import re
import sys
import unittest

import numpy as np


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))

from brdf import cases, directional, expectations, gauss, hemispheric, report


def coefficients(path):
    source = (ROOT/path).read_text()
    d = source.split("ggxDirectional(", 1)[1].split("}", 1)[0]
    m = source.split("ggxMean(", 1)[1].split("}", 1)[0]
    tables = re.findall(r"mat(?:4|3x4|4x4)f?\(([^()]*)\)", d)
    averages = re.findall(r"dot\(u(?:.xyz)?, vec[34]f?\(([^()]*)\)", m)
    groups = [np.array([float(v) for v in group.split(",")]) for group in tables+averages]
    if [len(group) for group in groups] != [16, 16, 12, 12, 4, 4, 3, 3]:
        raise ValueError("Check shader coefficient extraction")
    return groups


def polynomial(coefficients, x, y):
    return np.polynomial.polynomial.polyval2d(*np.broadcast_arrays(x, y), coefficients.reshape(-1, 4))


def fit(tables, alpha, nv):
    """Use shader tables with an independent polynomial evaluator."""
    v = np.maximum(.023, nv)
    x = 1-v/np.sqrt(v*v*(1-alpha*alpha)+alpha*alpha)
    y = np.sqrt(v+alpha)
    z = alpha/(v+alpha)
    den = polynomial(tables[1], alpha, x)
    den_edge = polynomial(tables[3], y, z)
    if np.min(den) <= 0 or np.min(den_edge) <= 0:
        raise ValueError("Directional fit crossed a pole")
    loss = np.clip(polynomial(tables[0], alpha, x)/den, 0, 1)
    edge = (1-v)**3*polynomial(tables[2], y, z)/den_edge
    return np.stack((1-loss, np.clip(edge, 0, 1-loss)), axis=-1)


def average(tables, roughness):
    num, den, num_edge, den_edge = (np.polynomial.polynomial.polyval(roughness, p) for p in tables[4:])
    return np.stack((1-roughness**4*num/den, num_edge/den_edge), axis=-1)


def furnace(tables):
    # Interleave the fit grid. Integrate the exact single-scatter lobe and
    # the fitted view/light terms separately. This avoids missing narrow peaks
    # when the lobe width falls far below uniform incident-light sample spacing.
    r = np.r_[.08, np.linspace(.086, .996, 31), 1.]
    v = np.r_[np.geomspace(.023, .2, 13), np.linspace(.22, 1, 18)]
    truth = directional(r[:, None]**2, v, order=68)
    d = fit(tables, r[:, None]**2, v)
    mu, wt = gauss(96)
    incident = fit(tables, r[:, None]**2, mu)
    integrated = np.einsum("rlk,l->rk", incident, 2*wt*mu)[:, None]
    mean = average(tables, r)[:, None]
    mean_truth = hemispheric(r**2, order=52)[:, None]
    white, environment, highest = 0., 0., 0.
    for metal in np.linspace(0, 1, 5):
        for base in (1., .86, .48, .1, 0.):
            f0 = .04*(1-metal) + base*metal
            f = (20*f0+1)/21
            scatter = f*f*mean[..., 0]/(1-f*(1-mean[..., 0]))

            def single(terms):
                return terms[..., 0]*f0+terms[..., 1]*(1-f0)

            def spec(terms):
                return single(terms) + scatter*(1-terms[..., 0])

            diffuse = base*(1-metal)*(1-spec(d))
            transmission = (1-spec(integrated))/np.maximum(1e-6, 1-spec(mean))
            returning = scatter*(1-d[..., 0])*(1-integrated[..., 0])/(1-mean[..., 0])
            total = single(truth)+returning+diffuse*transmission
            highest = max(highest, total.max())
            environment = max(environment, np.abs(total-(spec(d)+diffuse)).max())
            if base == 1 and metal in (0, 1):
                white = max(white, np.abs(total-1).max())
    return dict(pairs=len(r)*len(v), furnaceSamples=len(r)*len(v)*25,
                peakDirectional=float(np.abs(d-truth).max()),
                peakAverage=float(np.abs(mean-mean_truth).max()),
                peakWhiteError=float(white), peakDirectSkyError=float(environment),
                maximumPower=float(highest))


class Shading(unittest.TestCase):
    def test_closed_form_rough_ggx(self):
        v = np.array([.023, .047, .13, .57, .81, 1.])
        # At alpha=1, azimuth cancels and the isotropic Smith integral
        # reduces to the integral of l/(l+v) for l in [0,1].
        np.testing.assert_allclose(directional(1, v, 80)[:, 0], 1-v*np.log1p(1/v), atol=1e-5, rtol=0)

    def test_reciprocal_reference_and_gates(self):
        rows = cases()
        y = expectations(rows)
        self.assertTrue(report(rows, y, y)["passed"])
        self.assertGreater(y[0, 4], .8)
        self.assertLess(y[1, 4], .041)
        for column in (0, 3, 4, 7):
            damaged = y.copy()
            damaged[0, column] += .2
            self.assertFalse(report(rows, damaged, y)["passed"])
        with self.assertRaises(ValueError):
            report(rows, y[:-1], y)

    def test_shader_tables_and_energy(self):
        gl = coefficients("shaders/environment.glsl")
        wg = coefficients("web/gpu/lighting.wgsl")
        for a, b in zip(gl, wg, strict=True):
            np.testing.assert_array_equal(a, b)
        summary = furnace(gl)
        self.assertLess(summary["peakDirectional"], .0025)
        self.assertLess(summary["peakAverage"], .0002)
        self.assertLess(summary["peakWhiteError"], .004)
        self.assertLess(summary["peakDirectSkyError"], .004)
        self.assertLess(summary["maximumPower"], 1.004)


if __name__ == "__main__":
    if sys.argv[1:] == ["--report"]:
        print(json.dumps(furnace(coefficients("shaders/environment.glsl")), indent=2))
    else:
        unittest.main()
