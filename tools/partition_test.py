#!/usr/bin/env python3
"""Exercise the public game builder without Cargo, WebAssembly or a graphics driver."""
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

if __package__:
    from . import paged
else:
    import paged

ROOT = Path(__file__).resolve().parents[1]
POINTS = [(-1., -1., 0.), (1., -1., 0.), (0., 1., 0.)]
TRIANGLE = struct.pack("<3I", 0, 1, 2)


def level():
    # One shared triangle in an otherwise empty stage.
    data = bytearray(204)
    struct.pack_into("<8sIIIf", data, 0, b"SCWORLD\x01", 0, 0, 1, 2.)
    struct.pack_into("<6f", data, 180, 0, 2, 7, 0, -0.15, 60)
    data += struct.pack("<II", 3, 3)
    for p in POINTS:
        data += struct.pack("<12f", *p, 0, 0, 1, 0, 0, 1, 1, 1, 0)
    return data + TRIANGLE


def seal(data):
    # Recompute both checksums to test structure independently of corruption.
    prefix, = struct.unpack_from("<I", data, 8)
    struct.pack_into("<I", data, 96+52, zlib.crc32(data[prefix:]))
    struct.pack_into("<I", data, 48, zlib.crc32(data[:48] + data[52:prefix]))
    return data


def partition(proxy=0):
    # A full-detail shared triangle and a cheaper, independently declared proxy.
    def actor(kind, flags):
        return struct.pack("<HHBBBb18fI", 1, kind, flags, 0, 0, -1,
                           0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0.5, 0, 0, 1, 1, 0, 0)
    prefix = 64 + 32 + 64 + 84
    data = bytearray(64)
    struct.pack_into("<8sIIIf8I", data, 0, b"SCPART\x00\x01", prefix, prefix+84, 1, 32.,
                     1, 1, 1, 84, 64, 32, 0, 1 << proxy)
    tag = zlib.crc32(struct.pack("<I", 3) + b"".join(struct.pack("<3f", *p) for p in POINTS) + TRIANGLE)
    data += struct.pack("<I6fI", 0, 0, 0, 0, 1, 1, 0, tag)
    data += struct.pack("<ii6f8I", -1, 2, -2, -2, -2, 2, 2, 2, prefix, 84, 1, 0, 1, 0, 0, 0)
    return seal(data + actor(proxy, 4) + actor(100, 0))


class PartitionPackaging(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.scene = self.root / "base.scw"
        self.pack = self.root / "city.scpart"
        self.game = self.root / "game.toml"
        self.scene.write_bytes(level())
        self.pack.write_bytes(partition())
        self.toml = '[game]\nlevel="base.scw"\npartition="city.scpart"\n[engine]\nmodules=[]\n'
        self.game.write_text(self.toml)
        self.cli = ["--modules", "", "--level", self.scene, "--partition", self.pack]

    def plan(self, *args, error=None):
        p = subprocess.run([sys.executable, "build.py", "--plan", *args], cwd=ROOT,
                           capture_output=True, text=True)
        if error is not None:
            self.assertEqual(p.returncode, 2, p.stderr)
            self.assertIn(error, p.stderr)
            self.assertNotIn("Traceback", p.stderr)
            return
        self.assertEqual(p.returncode, 0, p.stderr)
        return json.loads(p.stdout)

    def test_feature_selection_and_delivery(self):
        plan = self.plan(*self.cli)
        self.assertEqual(self.plan("--game", self.game), plan)
        self.assertEqual(plan["required"], ["levels", "partition", "renderer"])
        self.assertFalse(plan["external"])
        self.assertNotIn("virtual_geometry", plan["modules"])
        self.assertNotIn("partition", self.plan("--level", self.scene, "--modules", "")["modules"])
        stream = self.plan(*self.cli, "--stream", "--native", self.root / "viewer")
        self.assertTrue(stream["external"])
        self.assertEqual(stream["partition"], plan["partition"])
        info = plan["partition"]
        self.assertEqual((info["cells"], info["actors"], info["proxies"], info["slots"]), (1, 1, 1, [0]))
        self.assertEqual((info["initial_bytes"], info["bytes"]), (244, 328))
        self.assertEqual(info["sha256"], hashlib.sha256(self.pack.read_bytes()).hexdigest())

    def test_override_and_inference_from_proxy(self):
        other = self.root / "alternative.scpart"
        for kind, module in [(8, "flora"), (7, "scans")]:
            other.write_bytes(partition(kind))
            plan = self.plan("--game", self.game, "--partition", other)
            self.assertEqual(plan["dependency_paths"][module], ["partition", module])
        self.game.write_text(self.toml + 'exclude=["scans"]\n')
        self.plan("--game", self.game, "--partition", other, error="partition -> scans")

    def test_level_compatibility_and_collisions(self):
        self.plan("--partition", self.pack, error="needs a .scw level")
        self.plan(*self.cli, "--report", self.pack, error="Output collision")
        self.plan(*self.cli, "--virtual", "0=no.scmesh", error="shared by the partition")
        data = level()
        # The altered triangle still has exactly the original bounding box.
        struct.pack_into("<f", data, 204+8+2*48, 0.25)
        self.scene.write_bytes(data)
        self.plan(*self.cli, error="differs at partition mesh slot 0")
        self.game.write_text('partition="other.scpart"\n' + self.toml)
        self.plan("--game", self.game, error="single partition")

    def test_each_region_is_checked(self):
        for pos, part in [(0, "header"), (64, "directory"), (161, "directory"), (-1, "payload")]:
            bad = partition()
            bad[pos] ^= 1
            self.pack.write_bytes(bad)
            self.plan(*self.cli, error="Invalid SCPART " + part)
        for pos, fmt, value in [(96+32, "I", 245), (96+8, "f", 3.), (160, "H", 2),
                                (164, "B", 0), (244, "H", 0), (246, "H", 101),
                                (244+8, "f", float("nan")), (244+8, "f", 30.),
                                (244+56, "f", -1.)]:
            with self.subTest(pos=pos):
                bad = partition()
                struct.pack_into("<" + fmt, bad, pos, value)
                self.pack.write_bytes(seal(bad))
                with self.assertRaisesRegex(ValueError, "Invalid SCPART"):
                    paged.scan_partition(self.pack)

    def test_sidecar_at_each_destination_is_immutable(self):
        info, _ = paged.scan_partition(self.pack)
        outputs = [self.root / subdir / "game" for subdir in ["web", "linux", "sdk"]]
        for _ in range(2):
            paged.stage({None: self.pack}, [info], outputs)
        for path in outputs:
            target = path.with_name(info["filename"])
            self.assertEqual(target.read_bytes(), self.pack.read_bytes())
        with self.assertRaisesRegex(ValueError, "Partition output collision"):
            paged.stage({None: self.pack}, [info], outputs, target)
        target.write_bytes(b"reserved")
        with self.assertRaisesRegex(ValueError, "Partition output collision"):
            paged.stage({None: self.pack}, [info], outputs)
        self.assertEqual(target.read_bytes(), b"reserved")

    def test_source_change_never_publishes_stale_filename(self):
        info, _ = paged.scan_partition(self.pack)
        self.pack.write_bytes(partition(7))
        with self.assertRaisesRegex(ValueError, "source changed"):
            paged.stage({None: self.pack}, [info], [self.root / "game"])
        self.assertFalse((self.root / info["filename"]).exists())


if __name__ == "__main__":
    unittest.main()
