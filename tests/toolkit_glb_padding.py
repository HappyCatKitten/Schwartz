"""UE's GLB exporter can leave alignment bytes uninitialised between views."""
import struct
import unittest

from tools.agent.unreal_sections import normalise_padding


def chunk(body, extra=b""):
    return struct.pack("<I4s", len(body), b"BIN\0") + body + extra


def views(*records):
    return {"bufferViews": [dict(byteOffset=x, byteLength=n) for x, n in records]}


class GlbAlignment(unittest.TestCase):
    def test_packed_indices(self):
        for count in (341, 342, 343, 344):
            with self.subTest(count=count):
                # The actual boat has a 342-byte index view then a float at 344.
                doc = views((344, 4), (0, count))
                data = b"\xff" * count
                position = struct.pack("<f", -0.75)
                tail = struct.pack("<I4s4s", 4, b"TEST", b"\xab" * 4)
                good = chunk(data + bytes(344-count) + position, tail)
                dirty = chunk(data + b"\x7e" * (344-count) + position, tail)
                self.assertEqual(normalise_padding(doc, dirty), good)
                self.assertIs(normalise_padding(doc, good), good)

    def test_overlapping_views_and_trailing_padding(self):
        data = chunk(b"ABCDXYZ!")
        doc = views((0, 3), (2, 2), (4, 3))
        self.assertEqual(normalise_padding(doc, data), chunk(b"ABCDXYZ\0"))

    def test_preserve_non_alignment_gaps_and_external_streams(self):
        data = chunk(b"ABC.....defg")
        self.assertIs(normalise_padding(views((0, 3), (8, 4)), data), data)
        doc = views((0, 3), (4, 8))
        doc["extensionsUsed"] = ["EXT_meshopt_compression"]
        self.assertIs(normalise_padding(doc, data), data)
        doc = views((0, 12))
        doc["bufferViews"].append({"buffer": 1, "byteLength": 120})
        self.assertIs(normalise_padding(doc, data), data)

    def test_invalid_layout_fails(self):
        with self.assertRaisesRegex(ValueError, "outside"):
            normalise_padding(views((0, 5)), chunk(b"data"))
        with self.assertRaisesRegex(ValueError, "Truncated"):
            normalise_padding(views((0, 4)), chunk(b"data")[:-1])


if __name__ == "__main__":
    unittest.main()
