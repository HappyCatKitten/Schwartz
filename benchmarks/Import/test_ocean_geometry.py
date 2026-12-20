"""CPU geometry fixtures for the Unreal import path. No editor, GPU or external assets needed."""
from itertools import product
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest

import numpy as np


HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("SCHWARTZ_ROOT", HERE.parents[1])).resolve()
sys.path[:0] = [str(HERE), str(ROOT)]

import ocean_geometry as g
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene
from tools.agent.unreal_landscape import write_landscape
from tools.agent.unreal_sections import restore_sections


def merged_glb(path, bad_index=False, bad_position=False):
    """Three source sections A/B/A with one UV seam across a coplanar edge."""
    a, b, c, d = [1, 2, -3], [1, 2, -2], [2, 2, -2], [2, 2, -3]
    sections = np.array([[a, b, c], [a, d, [1, 3, -3]], [a, c, d]], dtype="<f4")
    # Two UV islands of opposite sign on the horizontal face, one upright face.
    uv = np.array([[[0, 0], [0, 1], [1, 1]], [[0, 0], [1, 0], [0, 1]],
                   [[1, 0], [0, 1], [0, 0]]], dtype="<f4")
    tangents = np.array([[1, 0, 0, -1], [1, 0, 0, 1], [-1, 0, 0, 1]], dtype="<f4")
    normals = np.array([[0, 1, 0], [0, 0, 1], [0, 1, 0]], dtype="<f4")
    view, accessor, primitives, binary = [], [], [], bytearray()

    def put(data):
        i = len(view)
        view.append(dict(buffer=0, byteOffset=len(binary), byteLength=data.nbytes))
        binary.extend(data.tobytes())
        kind = "SCALAR" if data.ndim == 1 else f"VEC{data.shape[1]}"
        accessor.append(dict(bufferView=i, count=len(data), type=kind,
                             componentType=5125 if kind == "SCALAR" else 5126))
        return i

    for slot, ids in enumerate(([0, 2], [1])):
        p = sections[ids].reshape(-1, 3)
        attr = dict(POSITION=put(p), NORMAL=put(np.repeat(normals[ids], 3, axis=0)),
                    TANGENT=put(np.repeat(tangents[ids], 3, axis=0)),
                    TEXCOORD_0=put(uv[ids].reshape(-1, 2)), TEXCOORD_1=put(p[:, [0, 2]]*.25))
        ix = np.zeros(6, "<u4") if slot == 0 else np.arange(3, dtype="<u4")
        primitives.append(dict(material=slot, indices=put(ix), attributes=attr))
        accessor[attr["POSITION"]].update(min=p.min(axis=0).tolist(), max=p.max(axis=0).tolist())

    def read_section(i):
        points = [SimpleNamespace(x=x*100, y=z*100, z=y*100) for x, y, z in sections[i]]
        if bad_position:
            points[0].y += 1
        return points, [0, 1, 3 if bad_index else 2]

    doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0)],
               materials=[dict(name="A"), dict(name="B")], meshes=[dict(primitives=primitives)],
               buffers=[dict(byteLength=len(binary))], bufferViews=view, accessors=accessor)
    # The first primitive starts with entirely in-range but wrong indices.
    repaired = restore_sections(doc, primitives, binary, [0, 1, 0], read_section)
    header = json.dumps(doc, separators=(",", ":")).encode()
    header += b" " * (-len(header) % 4)
    path.write_bytes(struct.pack("<4sIII4s", b"glTF", 2, 28+len(header)+len(binary), len(header), b"JSON")
                     + header + struct.pack("<I4s", len(binary), b"BIN\0") + binary)
    return repaired


def instances():
    # Quaternion with nonzero roll, pitch and yaw. All eight sign combinations.
    q = [.25, -.35, .2, (1-.25**2-.35**2-.2**2)**.5]
    for i, signs in enumerate(product([1, -1], repeat=3)):
        yield dict(cls="StaticMeshActor", actor="group", component="ISM", instance=i,
                   mesh="/Game/Fixture", name=f"part_{i}", p=[400+i*100, -500, 300],
                   q=q, s=[v*s for v, s in zip([2, 3, 4], signs)],
                   physics=dict(shape="box", center=[150, -250, 250], half=[50]*3, simulate=False))


class ImportTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name).resolve()
        self.path = self.folder/"fixture.glb"

    def test_bad_sections_rejected(self):
        with self.assertRaisesRegex(ValueError, "index"):
            merged_glb(self.path, bad_index=True)
        with self.assertRaisesRegex(ValueError, "order"):
            merged_glb(self.path, bad_position=True)

    def test_mirrored_materials_seams_and_collision(self):
        self.assertEqual(merged_glb(self.path), 1)
        source = g.glb(self.path)
        self.assertEqual(set(source), {0, 1})
        np.testing.assert_array_equal(source[0]["indices"], [[0, 1, 2], [3, 4, 5]])
        np.testing.assert_array_equal(source[1]["indices"], [[0, 1, 2]])
        for i, j in [(0, 3), (2, 4)]:
            p = source[0]
            np.testing.assert_array_equal(p["POSITION"][i], p["POSITION"][j])
            self.assertFalse(np.array_equal(p["TEXCOORD_0"][i], p["TEXCOORD_0"][j]))
            self.assertEqual(p["TANGENT"][i, 3], -p["TANGENT"][j, 3])
        rows = list(instances())
        manifest = dict(version=1, source=dict(project="Fixture", map="/Game/Example", units="cm", up="Z"),
                        meshes={"/Game/Fixture":dict(file=self.path.name, name="Fixture")}, actors=rows)
        bundle = self.folder/"scene.json"
        bundle.write_text(json.dumps(manifest))
        dest = self.folder/"cook"
        convert_scene(bundle, dest, size=8)
        doc = g.read(dest/"schwartz.json")
        world, pack, scene = assemble(dest, doc, self.folder)
        self.assertEqual(len(world.items), 2*len(rows))
        self.assertEqual(len(pack["materials"]), 2)
        runtime = self.folder/"fixture.scw"
        world.write(runtime)
        items, cache = g.scworld(runtime)
        np.testing.assert_array_equal(items, world.items)
        self.assertEqual(len(cache), 4)  # two material splits shared by four placements of each sign
        keys = {}
        for row, actor, meta, body in zip(rows, doc["actors"], scene["actors"],
                                          scene["chaos"]["bodies"], strict=True):
            parity = int(np.sign(np.prod(row["s"])))
            self.assertEqual(actor.get("mirror_x", False), parity < 0)
            np.testing.assert_allclose(actor["at"], g.source_world([0, 0, 0], row), atol=1e-8, rtol=0)
            self.assertEqual(meta["count"], 2)
            self.assertEqual(meta["triangles"], 3)
            expected = []
            for slot, original in source.items():
                item = items[meta["first"]+slot]
                model = int(item[1])
                self.assertEqual(keys.setdefault((parity, slot), model), model)
                v, ix = cache[model]
                pose = dict(at=item[3:6], rotation=item[6:9].astype(float), scale=item[9:12])
                p = original["POSITION"]
                transformed = g.source_world(p[:, [0, 2, 1]]*100, row)
                expected.extend(transformed)
                actual = g.world(v[:, :3], pose)
                np.testing.assert_allclose(actual, transformed, atol=3e-6, rtol=0)
                np.testing.assert_array_equal(ix, original["indices"][:, ::parity])
                np.testing.assert_array_equal(v[:, 6:8], original["TEXCOORD_0"])
                np.testing.assert_array_equal(v[:, 8:10], original["TEXCOORD_1"])
                np.testing.assert_array_equal(v[:, 11], 32+slot)
                t = original["TANGENT"]
                np.testing.assert_array_equal(np.sign(v[:, 10]), parity*t[:, 3])
                np.testing.assert_allclose(g.decode_tangent(v), t[:, :3]*[parity, 1, 1], atol=5e-7)
                # Independently infer world tangent/bitangent from the triangle UV derivatives.
                for face in ix:
                    uv = v[face, 6:8]
                    pos = actual[face]
                    du, dv = g.unit(np.linalg.solve(uv[1:]-uv[0], pos[1:]-pos[0]))
                    bitangent = np.cross(v[face, 3:6], g.decode_tangent(v[face])) * np.sign(v[face, 10:11])
                    frame = np.array([g.decode_tangent(v[face])[0], bitangent[0]])
                    expected_frame = g.unit(frame*pose["scale"]) @ g.orientation(pose).T
                    np.testing.assert_allclose(expected_frame, [du, dv], atol=1e-6)
                a, b, c = actual[ix].transpose(1, 0, 2)
                face_normal = g.unit(np.cross(b-a, c-a))
                normals = g.unit(v[:, 3:6]/pose["scale"]) @ g.orientation(pose).T
                np.testing.assert_allclose(normals, np.repeat(face_normal, 3, axis=0), atol=1e-6)
            np.testing.assert_allclose(meta["bounds"], [np.min(expected, axis=0), np.max(expected, axis=0)],
                                       rtol=0, atol=2e-6)
            # One box attached to both material draws. Compare all eight corners after transform.
            self.assertEqual(body[:4], [meta["name"], meta["first"], 2, 1])
            corners = np.array(list(product([-1, 1], repeat=3)))
            source_box = g.source_world(np.array(row["physics"]["center"]) + corners*50, row)
            cooked_box = (body[7:10]+corners*body[4:7]) @ g.orientation(actor).T + actor["at"]
            np.testing.assert_allclose(sorted(source_box.tolist()), sorted(cooked_box.tolist()),
                                       atol=1e-6, rtol=0)

    def test_invalid_runtime_indices_rejected(self):
        blob = struct.pack("<8s3I78fII36f3I", b"SCWORLD\x01", 1, 0, 1, *([0]*78),
                           3, 3, *([0]*36), 0, 1, 3)
        file = self.folder/"broken.scw"
        file.write_bytes(blob)
        with self.assertRaisesRegex(ValueError, "index"):
            g.scworld(file)

    def test_nonconstant_boundary_samples(self):
        grid = dict(x=0, z=0, dx=1, dz=1, width=2, depth=2)
        bed = dict(**grid, heights=[1, 2, 3, 8])
        extra = [[.5, 1], [1, .5], [.5, .5], [1.01, 1], [.25, .75], [.75, .25]]
        np.testing.assert_array_equal(g.grounding(ROOT, bed, grid, extra),
                                      [1, 2, 3, 8, 5.5, 5, 4.5, 1, 3.75, 3.25])

        # Subtracting a non-zero origin then dividing can push the far edge one ULP past 1.
        shifted = dict(grid, x=.1, z=-1.7, dx=.2, dz=.1)
        np.testing.assert_array_equal(g.grounding(ROOT, dict(shifted, heights=bed["heights"]),
                                                 shifted, []), [1, 2, 3, 8])

    def test_non_square_landscape(self):
        raw = np.full((17, 21), 32768, "<u2")
        raw[7, 9], raw[8, 10] = 33024, 31744
        dimensions = list(raw.shape[::-1])
        meta = write_landscape(self.path, *dimensions, raw.ravel().tolist(), [100, 200, 50])
        # Unreal XYZ cm, centre and half extents. Local heights range from -4 m to 1 m.
        np.testing.assert_allclose(meta["bounds"], [[1000, 1600, -150], [1000, 1600, 250]])
        data = g.glb(self.path)[0]
        v, ix = data["POSITION"], data["indices"]
        xz = (v[:, [0, 2]]/[1, 2]).astype(int)
        np.testing.assert_allclose(data["TEXCOORD_0"], xz/[20, 16], atol=1e-7)
        self.assertEqual(g.topology(xz, ix, dimensions)["projectedCells"], 320)
        self.assertEqual(g.raster(xz, v[:, 1], ix, raw, 1/256)["samples"], 357)
        # Flip winding, open a seam, then silently corrupt an omitted flat-band height.
        for broken in (ix[:, ::-1], ix[:-1], np.vstack([ix, ix[:1]])):
            with self.assertRaises(ValueError):
                g.topology(xz, broken, dimensions)
        raw[1, 2] += 1
        with self.assertRaisesRegex(ValueError, "R16"):
            g.raster(xz, v[:, 1], ix, raw, 1/256)


if __name__ == "__main__":
    unittest.main()
