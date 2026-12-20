#!/usr/bin/env python3
"""Analytic lightmap checks. No external level files required."""
from pathlib import Path
import unittest

import numpy as np

from lightmap import box, integrate, opaque_geometry, unit
from local import added_lights, emitting_samples, integrate_local, lamp


def quad(origin, across, forward):
    p, u, v = map(np.array, (origin, across, forward))
    vertices = np.array([p, p + u, p + v, p + v + u])
    normals = np.tile(unit(np.cross(u, v)), (4, 1))
    chart = np.array([[0, 0], [1, 0], [0, 1], [1, 1]])
    return np.concatenate([vertices, normals, chart, chart], axis=1)[
        [[0, 1, 2], [1, 3, 2]]].astype("<f4")


GROUND = quad([-1, 0, -1], [0, 0, 2], [2, 0, 0])
WALL = quad([1.01, 0, -4], [0, 0, 8], [0, 4, 0])
CEILING = quad([-10, .08, -10], [20, 0, 0], [0, 0, 20])


def trace(mesh, *blockers, sun=(0., 1., 0.), white=1., threads=1):
    dim = 32
    receiver = dict(tris=mesh, rect=(0, 0, dim), material=0)
    others = [dict(tris=b, rect=(0, 0, 0), material=1) for b in blockers]
    maps = np.array([[[0.]], [[white]]], dtype="<f4")
    result, info = integrate(Path(__file__).with_name("trace-light"),
                             [receiver, *others], maps, dim, unit(np.array(sun)), 0.,
                             512, 16, threads)
    assert info["uvOverlapConflicts"] == 0
    assert info["chartCenters"] == (dim-4)**2
    return result[2:-2, 2:-2]


class Visibility(unittest.TestCase):
    def test_skip_only_nonreceiving_window_panes(self):
        light = dict(actor=dict(materials=["/Game/Emiss_blue"]), rect=(0, 0, 0))
        wall = dict(actor=dict(materials=["/Game/Wall"]), rect=(8, 8, 32))
        pane = dict(actor=dict(materials=["/Game/Glass"]), rect=(0, 0, 0))
        self.assertEqual(opaque_geometry([wall, pane, light]), [wall, light])
        pane["rect"] = (8, 8, 32)
        with self.assertRaises(ValueError):
            opaque_geometry([pane])

    def test_horizontal_receives_entire_dome(self):
        floor = trace(GROUND)
        self.assertTrue(np.all(floor == [255, 255, 0, 255]))

    def test_vertical_receives_half_dome(self):
        wall = trace(WALL, sun=(-1., 0., 0.))
        self.assertTrue(np.all((wall[..., 0] >= 124) & (wall[..., 0] <= 131)))
        self.assertTrue(np.all(wall[..., 1:] == [255, 0, 255]))

    def test_close_ceiling_darkens_sky_and_ambient(self):
        floor = trace(GROUND, CEILING)
        self.assertLess(float(floor[..., 0].mean()), .5)
        self.assertTrue(np.all(floor[..., 1:3] == 0))
        # A cosine hemisphere has density 2c in zenith cosine c. Integrate
        # smoothstep(k/c) over c in [0,1], where k = ceiling distance / 2 m.
        k = .08 / 2
        expected = 255 * k*k * (6*np.log(1/k) - 3 + 4*k)
        self.assertAlmostEqual(float(floor[..., 3].mean()), expected, delta=1.)

    def test_secondary_diffuse_scales_with_reflectance(self):
        a = trace(GROUND, WALL, sun=(-1., 1., 0.), white=1.)
        b = trace(GROUND, WALL, sun=(-1., 1., 0.), white=.25)
        self.assertGreater(float(a[..., 2].mean()), 30.)
        self.assertLessEqual(np.abs(a[..., 2].astype(int) - 2*b[..., 2].astype(int)).max(), 1)
        self.assertTrue(np.array_equal(a[..., [0, 1, 3]], b[..., [0, 1, 3]]))

    def test_parallel_reproducibility(self):
        params = dict(sun=(-1., 1., 0.), white=.6)
        a = trace(GROUND, WALL, threads=1, **params)
        b = trace(GROUND, WALL, threads=3, **params)
        self.assertTrue(np.array_equal(a, b))

    def test_procedural_floor_alignment(self):
        vertices, normals, uv, chart, _ = box(True)
        self.assertTrue(np.allclose(chart[:4], vertices[:4, [0, 2]] / 10 + .5))
        self.assertTrue(np.allclose(uv[:4], chart[:4] * 16))
        self.assertTrue(np.allclose(normals[:4], [0, 1, 0]))
        self.assertTrue(np.allclose(vertices[:4, 1], 0))


def trace_local(lamps, blocker=None, wall_rgb=(1., 1., 1.), bounce=True):
    size = 64
    items = [dict(tris=GROUND, rect=(0, 0, 32), material=0)]
    if blocker is not None:
        items.append(dict(tris=blocker, rect=(32, 0, 32), material=1))
    maps = np.array([[[[.25, .25, .25]]], [[wall_rgb]]], dtype="<f4")
    encoded = integrate_local(Path(__file__).with_name("trace-local"), items, maps,
                              size, lamps, 512, 16, 8, 2, bounce=bounce)
    return (np.exp2(encoded[2:30, 2:30].astype(float) * (14/255)) - 1)/32


class LocalLighting(unittest.TestCase):
    def test_point_power_and_color(self):
        lamp_rgb = np.array([1., .5, .25])
        light = lamp([0, 2, 0], np.pi*lamp_rgb, 10)
        value = trace_local([light], bounce=False)
        expected = lamp_rgb * (1-(2/10)**4)**2 / (4+.18)
        self.assertTrue(np.allclose(value[13:15, 13:15].mean(axis=(0, 1)), expected,
                                    rtol=.03, atol=.001))

    def test_fully_blocked_local_light(self):
        light = lamp([0, 1, 0], [1., 1., 1.], 10)
        self.assertTrue(np.all(trace_local([light], CEILING) == 0))

    def test_spotlight_orientation_and_indirect_color(self):
        spot = lamp([0, 1, 0], [20., 20., 20.], 6, direction=[1., 0., 0.],
                    inner=20., outer=25.)
        green = (0., 1., 0.)
        direct = trace_local([spot], WALL, green, bounce=False)
        indirect = trace_local([spot], WALL, green, bounce=True)
        self.assertTrue(np.all(direct == 0))
        self.assertTrue(np.all(indirect[..., [0, 2]] == 0))
        self.assertGreater(float(indirect[..., 1].mean()), .05)

    def test_zero_power_disables_a_light(self):
        self.assertEqual(list(added_lights({"lights": [{"power": 0}]})), [])
        self.assertIsNone(lamp([0, 0, 0], [0., 0., 0.], 0))
        self.assertTrue(np.all(trace_local([]) == 0))

    def test_emitter_area_and_color(self):
        data = np.zeros((4, 4, 3))
        data[0, 0] = [1., .6, .25]
        faces, weights, fractions, rgb = emitting_samples(GROUND, data)
        self.assertEqual(len(faces), 1)
        self.assertTrue(np.allclose(weights.sum(axis=1), 1.))
        # One triangle covers 8 texture texels on this plane.
        self.assertTrue(np.allclose(fractions, [1./8]))
        self.assertTrue(np.allclose(rgb[0], data[0, 0]))

    def test_shared_uv_diagonal_conserves_flux(self):
        data = np.zeros((4, 4, 3))
        data[0, 3] = 1.
        faces, weights, fractions, _ = emitting_samples(GROUND, data)
        self.assertEqual(len(faces), 2)
        self.assertTrue(np.allclose(fractions, [1./16, 1./16]))
        self.assertTrue(np.all(weights >= 0.))

    def test_fully_emissive_tiled_triangle_has_unit_fraction(self):
        tiled = GROUND.copy()
        tiled[..., 6:8] = tiled[..., 6:8] * [-2., 2.] + [.37, -.04]
        ids, _, fractions, _ = emitting_samples(tiled, np.ones((5, 6, 3)))
        self.assertTrue(np.allclose(np.bincount(ids, fractions), [1., 1.]))


if __name__ == "__main__":
    unittest.main()
