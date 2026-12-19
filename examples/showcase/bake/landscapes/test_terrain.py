#!/usr/bin/env python3
"""Small, self-contained lighting tests without level files."""
from pathlib import Path
import struct
import unittest

import numpy as np

from terrain_bake import pack_scene, trace, transforms, unit


def plane(first, a, b):
    p, u, v = map(np.array, (first, a, b))
    vertices = np.array([p, p+u, p+v, p+u+v])
    normal = np.tile(unit(np.cross(u, v)), (4, 1))
    uv = np.array([[0, 0], [1, 0], [0, 1], [1, 1]])
    faces = np.array([[0, 1, 2, 4], [1, 3, 2, 4]], dtype="<u4")
    return np.concatenate([vertices,normal,uv], axis=1).astype("<f4"), faces


# Ground size is 4 by 5 metres at .25 m per grid interval.
CANOPY = plane([-2., 0., -2.5], [4., 0., 0.], [0., 0., 5.])
WALL = plane([1., 0., -3.], [0., 0., 6.], [0., 4., 0.])


def bake(model=None, mask_value=None, sun=(0., 1., 0.), white=1., mirror=False,
         threads=1, ridge=False, tide=None):
    heights = np.zeros((21, 17), dtype="<f4")
    if ridge:
        heights[:, 10] = 2.
    weights = np.zeros((*heights.shape, 4), dtype="u1")
    weights[..., 0] = 255
    props = bytearray()
    for i in range(5):
        cutout = i == 4 and mask_value is not None
        props.extend(struct.pack("<ffII", .03, .3333, int(cutout), 0 if cutout else 0xffffffff))
    albedo = np.zeros((5, 2, 2), dtype="<f4")
    albedo[4] = white
    masks = np.zeros((1, 8, 8), dtype="u1")
    if mask_value is not None:
        masks[:] = mask_value
    instances = np.empty(int(model is not None), dtype=[("mesh", "<u4"),
                         ("xf", "<f4", (3, 4)), ("normal", "<f4", (3, 3))])
    if len(instances):
        y = .2 if model is CANOPY else 0.
        xf, normals = transforms(np.array([[-6100., -9200., y*100., 0., 0., 0., 1.,
                                             -1. if mirror else 1., 1., 1.]]))
        instances[0] = (0, xf[0], normals[0])
    header = (64, 96, 12, threads, 32, unit(np.asarray(sun)), 0.)
    meshes = [model] if model is not None else []
    blob = pack_scene(header, meshes, instances, heights, weights, props, albedo, masks, tide=tide)
    return trace(Path(__file__).with_name("trace-terrain"), blob, 64, len(instances))


class TerrainTests(unittest.TestCase):
    def test_isolated_plane(self):
        image, sky, solar = bake()
        self.assertTrue(np.all(image == [255,255,0,255]))
        self.assertEqual(len(sky)+len(solar), 0)

    def test_shadow_through_cutout(self):
        alpha = np.zeros((8, 8), dtype="u1")
        alpha[:, 4:] = 255
        image, sky, solar = bake(CANOPY, alpha)
        self.assertTrue(np.all(image[10:70, 10:25, 1] == 255))
        self.assertTrue(np.all(image[10:70, 40:54, 1] == 0))
        self.assertGreater(float(image[20:60, 10:25, 0].mean()), 234)
        self.assertLess(float(image[20:60, 40:54, 0].mean()), 28)
        self.assertLess(float(image[20:60, 40:54, 3].mean()), 60)
        self.assertGreater(float(sky[0]), .95)
        self.assertEqual(float(solar[0]), 1.)

    def test_mirrored_mask(self):
        alpha = np.zeros((8, 8), dtype="u1")
        alpha[:, 4:] = 255
        image, _, _ = bake(CANOPY, alpha, mirror=True)
        self.assertTrue(np.all(image[10:70, 10:25, 1] == 0))
        self.assertTrue(np.all(image[10:70, 40:54, 1] == 255))

    def test_cutout_threshold(self):
        below = bake(CANOPY, 84)[0]
        above = bake(CANOPY, 85)[0]
        self.assertTrue(np.all(below[..., 1] == 255))
        self.assertTrue(np.all(above[..., 1] == 0))

    def test_secondary_diffuse_response(self):
        full = bake(WALL, sun=(-1., 1., 0.))[0][..., 2].astype(int)
        dim = bake(WALL, sun=(-1., 1., 0.), white=.25)[0][..., 2].astype(int)
        self.assertGreater(full.mean(), 20.)
        self.assertLessEqual(np.abs(full - 2*dim).max(), 1)

    def test_heightfield_casts_shadows(self):
        image = bake(sun=(1., .5, 0.), ridge=True)[0]
        self.assertTrue(np.all(image[10:70, 5:32, 1] == 0))
        self.assertTrue(np.all(image[10:70, 50:61, 1] == 255))
        self.assertGreater(float(image[10:70, 5:32, 0].mean()), 0.)

    def test_tide_receives_shadows_at_the_actual_waterline(self):
        low = bake(CANOPY, 255, tide=.1)[0]
        high = bake(CANOPY, 255, tide=.3)[0]
        self.assertTrue(np.all(low[..., 1] == 0))
        self.assertTrue(np.all(high[..., 1] == 255))

    def test_parallel_reproducibility(self):
        a = bake(WALL, sun=(-1., 1., 0.), threads=1)
        b = bake(WALL, sun=(-1., 1., 0.), threads=3)
        for x,y in zip(a,b):
            self.assertTrue(np.array_equal(x,y))

    def test_zero_axis_and_quaternion(self):
        q = np.sqrt(.5)
        xf, n = transforms(np.array([[100., 200., 300., 0., 0., q, q, 1., 0., .75]]))
        self.assertTrue(np.allclose(xf[0,:,3], [1., 3., 2.]))
        self.assertTrue(np.allclose(xf[0,:,0], [0., 0., 1.]))
        self.assertTrue(np.allclose(xf[0,:,:3] @ n[0].T, np.eye(3)))


if __name__ == "__main__":
    unittest.main()
