"""Check both shaders' directional GGX fits. Run python3 tests/microfacet.py."""

from math import cos, sin, sqrt, tau
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]


def matrices(path):
    body = (ROOT / path).read_text().split("ggxEnergy(", 1)[1].split("}", 1)[0]
    return [[float(c) for c in m.split(",")]
            for m in re.findall(r"mat3(?:x3f)?\(([^()]*)\)", body)]


def fit(coefficients, nv, a):
    """Evaluate the same column-major rational polynomials as the GPU."""
    def evaluate(m, x):
        return sum(m[3*i+j] * x**i * a**j for i in range(3) for j in range(3))

    def ratio(i, x):
        return evaluate(coefficients[i], x) / evaluate(coefficients[i+1], x)

    mu = nv / sqrt(nv*nv * (1-a*a) + a*a)
    loss = max(0., ratio(0, mu))
    grazing = min(1., max(0., (1-nv)**2 * ratio(2, sqrt(nv))))
    return loss, grazing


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
        self.assertEqual(list(map(len, coeffs)), [9]*4)
        self.assertEqual(coeffs, matrices("web/gpu/lighting.wgsl"))
        errors = []
        for rough in (.08, .14, .23, .36, .51, .65, .87, 1.):
            for nv in (.023, .05, .09, .16, .32, .5, .76, 1.):
                a = rough*rough
                loss, grazing = fit(coeffs, nv, a)
                unit, edge = integrate(nv, a)
                for f0 in (0., .04, .5, 1.):
                    gain = 1 + f0*loss
                    sky = (f0 + (1-f0)*grazing) * gain / (1+loss)
                    direct = (f0*unit + (1-f0)*edge)*gain
                    self.assertTrue(0 <= sky <= 1)
                    if f0 == 1:
                        self.assertAlmostEqual(sky, 1)
                    errors.append(abs(sky-direct))
        self.assertLess(max(errors), .02)
        self.assertLess(sum(errors)/len(errors), .003)


if __name__ == "__main__":
    unittest.main()
