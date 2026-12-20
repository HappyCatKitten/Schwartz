"""Check both shaders' directional GGX fits. Run python3 tests/microfacet.py."""

from math import cos, sin, sqrt, tau
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]


def matrices(path):
    body = (ROOT / path).read_text().split("ggxDirectional(", 1)[1].split("}", 1)[0]
    return [[float(c) for c in m.split(",")]
            for m in re.findall(r"mat(?:4|3x4|4x4)f?\(([^()]*)\)", body)]


def fit(coefficients, nv, a):
    """Directional missing energy and Schlick component from the two shader fits."""
    def evaluate(m, x, y):
        return sum(m[4*i+j] * x**i * y**j for i in range(len(m)//4) for j in range(4))

    def ratio(i, x, y):
        den = evaluate(coefficients[i+1], x, y)
        if den <= 0:
            raise ValueError("GGX fit pole")
        return evaluate(coefficients[i], x, y) / den

    nv = max(nv, .023)
    mu = nv / sqrt(nv*nv * (1-a*a) + a*a)
    loss = min(1., max(0., ratio(0, a, 1-mu)))
    edge = min(1.-loss, max(0., (1-nv)**3 * ratio(2, sqrt(nv+a), a/(nv+a))))
    return loss, edge


def integrate(nv, a, rings=96, sectors=96):
    """Sample GGX visible microfacet normals on a stratified disk.

    The reflection PDF cancels the normal distribution. Remaining factors
    are correlated Smith G2/G1 and the Schlick weight for F0=0.
    """
    vx = sqrt(1 - nv*nv)
    s = sqrt(nv*nv + (a*vx)**2)
    x, z = a*vx/s, nv/s
    total = edge = 0.
    for j in range(sectors):
        phi = (j + .5) * tau / sectors
        c, d = cos(phi), sin(phi)
        for i in range(rings):
            r = sqrt((i + .5)/rings)
            u = r*c
            v = .5 * ((1-z)*sqrt(1-u*u) + (1+z)*r*d)
            w = sqrt(max(0., 1-u*u-v*v))
            hx, hy, hz = a*(w*x-v*z), a*u, w*z+v*x
            inv = 1 / sqrt(hx*hx + hy*hy + hz*hz)
            vh = (hx*vx + hz*nv) * inv
            nl = 2*hz*inv*vh - nv
            if nl > 0:
                smith = (nv+s)*nl / (nl*s + nv*sqrt(nl*nl*(1-a*a) + a*a))
                total += smith
                edge += smith * (1-vh)**5
    return total/(rings*sectors), edge/(rings*sectors)


class Microfacet(unittest.TestCase):
    def test_directional_energy(self):
        coeffs = matrices("shaders/environment.glsl")
        self.assertEqual(list(map(len, coeffs)), [16, 16, 12, 12])
        self.assertEqual(coeffs, matrices("web/gpu/lighting.wgsl"))
        errors = []
        for rough in (.08, .14, .23, .36, .51, .65, .87, 1.):
            for nv in (.023, .05, .09, .16, .32, .5, .76, 1.):
                a = rough*rough
                loss, grazing = fit(coeffs, nv, a)
                unit, edge = integrate(nv, a)
                for f0 in (0., .04, .5, 1.):
                    sky = f0*(1-loss) + (1-f0)*grazing
                    direct = f0*unit + (1-f0)*edge
                    self.assertTrue(0 <= sky <= 1)
                    if f0 == 1:
                        self.assertAlmostEqual(sky+loss, 1)
                    errors.append(abs(sky-direct))
        self.assertLess(max(errors), .003)
        self.assertLess(sum(errors)/len(errors), .0006)


if __name__ == "__main__":
    unittest.main()
