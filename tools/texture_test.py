#!/usr/bin/env python3
"""Texture pack and delivery regressions. Run with Python 3.11+ from any directory."""
import base64
import contextlib
import hashlib
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
import zlib

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import build
from tools import paged, partition_test

PAGE = 132*132*4


def texture(width=512, height=256, flags=3):
    mip = max(width, height).bit_length()-8
    pages = sum(max(1, width >> (7+i))*max(1, height >> (7+i)) for i in range(mip+1))
    prefix = 64 + 4*pages
    data = bytearray(prefix)
    struct.pack_into("<8s10I", data, 0, b"SCTILE\0\x01", prefix, prefix+pages*PAGE,
                     width, height, mip, flags, pages, 128, 2, PAGE)
    for i in range(pages):
        tile = bytes([i % 256, i // 256, 150, 255]) * (PAGE//4)
        struct.pack_into("<I", data, 64+i*4, zlib.crc32(tile))
        data.extend(tile)
    struct.pack_into("<I", data, 48, zlib.crc32(data[:48] + data[52:prefix]))
    return data


class TexturePackaging(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.image = self.root / "image.sctex"
        self.data = texture()
        self.image.write_bytes(self.data)
        self.game = self.root / "game.toml"
        self.toml = '[game]\ntexture="image.sctex"\n[engine]\nmodules=[]\n'
        self.game.write_text(self.toml)
        self.cli = ["--modules", "", "--texture", self.image]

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

    def test_texture_selects_only_the_requested_module(self):
        plan = self.plan(*self.cli)
        self.assertEqual(self.plan("--game", self.game), plan)
        self.assertFalse(plan["external"])
        self.assertEqual(plan["modules"], ["culling", "geometry", "renderer", "scene", "texture_stream"])
        self.assertEqual(plan["dependency_paths"]["texture_stream"], ["texture", "texture_stream"])
        self.assertEqual(plan["webp_bytes"], 0)
        metadata = plan["texture"]
        self.assertEqual(metadata["sha256"], hashlib.sha256(self.data).hexdigest())
        self.assertEqual((metadata["pages"], metadata["mips"]), (11, 3))
        self.assertEqual((metadata["initial_bytes"], metadata["bytes"]), (108+PAGE, len(self.data)))
        self.assertEqual((metadata["slot"], metadata["srgb"], metadata["repeat"]), (0, True, True))
        stream = self.plan(*self.cli, "--stream", "--sdk-only", "--sdk", self.root / "game.mjs")
        self.assertTrue(stream["external"])
        self.assertEqual(stream["texture"], metadata)
        self.assertNotIn("texture_stream", self.plan("--modules", "")["modules"])

    def test_synchronized_material_archive_selects_only_its_dependencies(self):
        data = texture(256, 256, flags=2)
        data[7] = 2
        def seal(count):
            struct.pack_into("<I", data, 52, count)
            prefix, = struct.unpack_from("<I", data, 8)
            struct.pack_into("<I", data, 48, zlib.crc32(data[:48] + data[52:prefix]))
            self.image.write_bytes(data)
        for count in (0, 5, 65):
            seal(count)
            with self.assertRaisesRegex(ValueError, "material grid"):
                paged.scan_texture(self.image)
        seal(3)
        plan = self.plan(*self.cli)
        self.assertEqual(plan["modules"], ["culling", "geometry", "material_tiles",
                                                "renderer", "scene", "texture_stream"])
        self.assertEqual(plan["dependency_paths"]["material_tiles"], ["texture", "material_tiles"])
        self.assertEqual(plan["texture"]["format"], "bc3x4")
        self.assertEqual(plan["texture"]["materials"], 3)
        self.assertEqual(plan["texture"]["page_bytes"], PAGE)
        world = self.root / "world.scpart"
        part = partition_test.partition()
        part[244+7] = 248  # -8, material 2
        world.write_bytes(partition_test.seal(part))
        paged.scan_partition(world, materials=3)
        with self.assertRaisesRegex(ValueError, "Invalid SCPART actor"):
            paged.scan_partition(world)
        for plane in range(4):
            damage = data.copy()
            damage[-PAGE + plane*(PAGE//4)] ^= 1
            self.image.write_bytes(damage)
            with self.assertRaisesRegex(ValueError, "Invalid SCTILE page"):
                paged.scan_texture(self.image)

    def test_manifest_and_cli_errors(self):
        self.plan(*self.cli, "--texture", self.image, error="single texture")
        self.plan(*self.cli, "--report", self.image, error="Output collision")
        self.game.write_text(self.toml+'exclude=["texture_stream"]\n')
        self.plan("--game", self.game, error="texture -> texture_stream")
        self.game.write_text('texture="other.sctex"\n'+self.toml)
        self.plan("--game", self.game, error="single texture")
        self.game.write_text(self.toml.replace('"image.sctex"', '42'))
        self.plan("--game", self.game, error="game.texture must be a string")

    def test_rectangles_single_tile_and_override(self):
        other = self.root / "other.sctex"
        for w, h, count in [(128,128,1), (1024,128,15), (256,512,11), (512,512,21)]:
            other.write_bytes(texture(w, h, 0))
            record = self.plan("--game", self.game, "--texture", other)["texture"]
            self.assertEqual((record["width"], record["height"], record["pages"]), (w, h, count))
            self.assertFalse(record["repeat"] or record["srgb"])
            self.assertEqual(record["bytes"], 64+count*(PAGE+4))

    def test_header_directory_root_and_last_leaf_are_checked(self):
        for offset, part in [(0, "header"), (48, "directory"), (64, "directory"),
                             (108, "page 0"), (108+PAGE, "page 1"), (-1, "page 10")]:
            damaged = self.data.copy()
            damaged[offset] ^= 1
            self.image.write_bytes(damaged)
            self.plan(*self.cli, error="Invalid SCTILE "+part)
        for offset, value in [(8, 64), (12, 0), (16, 511), (20, 0), (20, 32768), (24, 0xffffffff),
                              (28, 4), (32, 0xffffffff), (36, 64), (40, 4), (44, 1), (60, 1)]:
            with self.subTest(offset=offset):
                damaged = self.data.copy()
                struct.pack_into("<I", damaged, offset, value)
                struct.pack_into("<I", damaged, 48, zlib.crc32(damaged[:48]+damaged[52:108]))
                self.image.write_bytes(damaged)
                with self.assertRaisesRegex(ValueError, "Invalid SCTILE"):
                    paged.scan_texture(self.image)
        for wrong_length in [self.data[:63], self.data[:-1], self.data+b"x"]:
            self.image.write_bytes(wrong_length)
            with self.assertRaisesRegex(ValueError, "Invalid SCTILE"):
                paged.scan_texture(self.image)

    def test_partition_and_geometry_slot_zero_do_not_alias(self):
        world = self.root / "world.scpart"
        level = self.root / "scene.scw"
        mesh = self.root / "mesh.scmesh"
        partition = partition_test.partition()
        partition[244+7] = 250  # Signed -6 material index
        world.write_bytes(partition_test.seal(partition))
        level.write_bytes(partition_test.level())
        plan = self.plan(*self.cli, "--level", level, "--partition", world, "--stream")
        self.assertEqual(plan["required"], ["levels", "partition", "renderer", "texture_stream"])
        # Exercise staging independently from the level's slot ownership.
        mesh.write_bytes(b"geometry sidecar")
        key = hashlib.sha256(mesh.read_bytes()).hexdigest()
        records = [plan["partition"], plan["texture"], dict(slot=0, sha256=key, filename="mesh.scmesh")]
        sources = {None: world, "texture": self.image, 0: mesh}
        outputs = [self.root / sub / "player" for sub in ("sdk", "game", "native")]
        for _ in range(2):
            paged.stage(sources, records, outputs)
        for output in outputs:
            for record in records:
                sidecar = output.with_name(record["filename"])
                self.assertEqual(hashlib.sha256(sidecar.read_bytes()).hexdigest(), record["sha256"])
        target = outputs[0].with_name(plan["texture"]["filename"])
        with self.assertRaisesRegex(ValueError, "Texture output collision"):
            paged.stage(sources, records, [outputs[0]], target)
        target.write_bytes(b"reserved")
        with self.assertRaisesRegex(ValueError, "Texture output collision"):
            paged.stage(sources, records, [outputs[0]])
        self.assertEqual(target.read_bytes(), b"reserved")

    def test_inline_and_streamed_sdk_host_selection(self):
        wasm = self.root / "stub.wasm"
        wasm.write_bytes(b"\0asm\x01\0\0\0")
        project = dict(title="Demo", objective="Test")
        modules = build.resolve({"texture_stream", "renderer"})
        meta = paged.scan_texture(self.image)
        args = SimpleNamespace(geometry={}, partition=None, texture=self.image, texture_info=meta,
                               sdk=self.root/"sdk.mjs", out=self.root/"game.html", sdk_only=False, compact=True)
        for stream in (False, True):
            args.stream = stream
            with contextlib.redirect_stdout(io.StringIO()):
                build.package(args, project, modules, False, {}, wasm, {})
            for file in (args.out, args.sdk):
                text = file.read_text()
                self.assertIn("class PageSource", text)
                self.assertIn("class TexturePages", text)
                self.assertNotIn("class PartitionPages", text)
                self.assertNotIn("class GeometryPages", text)
                self.assertEqual(meta["filename"] in text, stream)
                self.assertEqual(base64.b64encode(self.data).decode() in text, not stream)
            self.assertEqual("payload.project.texture.url,import.meta.url" in args.sdk.read_text(), stream)
        args.texture = None
        args.stream = False
        with contextlib.redirect_stdout(io.StringIO()):
            build.package(args, project, build.resolve({"renderer"}), False, {}, wasm, {})
        for file in (args.out, args.sdk):
            text = file.read_text()
            self.assertNotIn("TexturePages", text)
            self.assertNotIn("PageSource", text)
            self.assertNotIn("vt_mount", text)


if __name__ == "__main__":
    unittest.main()
