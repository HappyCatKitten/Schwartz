"""Independent checks for the imported-surface RGB boundary lattice and motion labels."""
import itertools
import unittest
from math import floor, sqrt


AXES = (4, 5, 3)


def encode(rgb):
    peak = max(rgb)
    if peak <= .0001:
        return 0
    r, g, b = [floor(sqrt(c / peak) * top + .5) for c, top in zip(rgb, AXES)]
    if g == 5:
        return 195 + 4*r + b
    if r == 4:
        return 215 + 4*g + b
    return 235 + 4*g + r


def decode(code):
    assert 195 <= code <= 254
    face, n = divmod(code - 195, 20)
    j, k = divmod(n, 4)
    q = [(j, 5, k), (4, j, k), (k, j, 3)][face]
    return tuple((v / top)**2 for v, top in zip(q, AXES))


class Emission(unittest.TestCase):
    def test_round_trip(self):
        for i in range(195, 255):
            self.assertEqual(encode(decode(i)), i)
            self.assertEqual(max(decode(i)), 1.0)

    def test_faces(self):
        available = set()
        for sample in itertools.product(range(5), range(6), range(4)):
            rgb = tuple((v/top)**2 for v, top in zip(sample, AXES))
            if max(rgb) == 1:
                code = encode(rgb)
                self.assertEqual(decode(code), rgb)
                available.add(code)
        self.assertEqual(available, set(range(195, 255)))

    def test_motion_and_materials(self):
        reserved = {0, 1, 2, 255} | set(range(3, 195))
        for rgb in itertools.product(range(9), repeat=3):
            i = encode(rgb)
            if max(rgb):
                self.assertNotIn(i, reserved)
                self.assertEqual(i, encode(tuple(131*x for x in rgb)))
            else:
                self.assertEqual(i, 0)
        self.assertEqual(decode(encode((.1, .1, .1))), (1, 1, 1))


if __name__ == "__main__":
    unittest.main()
