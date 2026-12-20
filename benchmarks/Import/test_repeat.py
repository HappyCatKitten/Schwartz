"""Control tests for the clean-conversion comparison."""
from pathlib import Path
import tempfile
from unittest import TestCase

import numpy as np

import repeat


class Checks(TestCase):
    def setUp(self):
        dir = tempfile.TemporaryDirectory()
        self.addCleanup(dir.cleanup)
        self.root = Path(dir.name)
        self.file = self.root / "assets/Test/mesh0.npz"
        self.file.parent.mkdir(parents=True)
        self.a = np.arange(60, dtype=np.float32)

    def test_hash_values_and_dimensions(self):
        np.savez(self.file, position=self.a)
        before = repeat.cooked_geometry(self.root)
        np.savez_compressed(self.file, position=self.a)
        self.assertEqual(before, repeat.cooked_geometry(self.root))
        for value in (self.a.reshape(-1,3), self.a.astype(np.float64), self.a+1):
            np.savez(self.file, position=value)
            self.assertNotEqual(before, repeat.cooked_geometry(self.root))

    def test_bad_values(self):
        with self.assertRaisesRegex(ValueError, "No cooked"):
            repeat.cooked_geometry(self.root)
        self.a[-1] = np.inf
        np.savez(self.file, position=self.a)
        with self.assertRaisesRegex(ValueError, "Nonfinite"):
            repeat.cooked_geometry(self.root)

    def test_reproducibility(self):
        a = dict(exportSections=dict(actors="unchanged", materials="aaa"), geometry="abc")
        b = dict(exportSections=dict(actors="unchanged", materials="bbb"), geometry="abc")
        repeat.compare(a,a)
        with self.assertRaisesRegex(ValueError, "materials"):
            repeat.compare(a,b)

    def test_source_links(self):
        outside = self.root/"outside"
        outside.write_bytes(b"untouched")
        inside = self.file.parent
        source = repeat.source_tree(inside)
        (inside/"test").symlink_to(outside)
        after = repeat.source_tree(inside)
        self.assertNotEqual(source,after)
        outside.write_bytes(b"changed")
        self.assertEqual(after,repeat.source_tree(inside))
        self.file.write_bytes(b"changed")
        self.assertNotEqual(after,repeat.source_tree(inside))
