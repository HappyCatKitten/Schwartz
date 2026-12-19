"""Shared, offline SCWORLD v1 cooker utilities for static, textured stages.

Only the build machine uses NumPy and SciPy. GLB inputs are uncompressed,
single-node static meshes exported in metres by Unreal's glTF exporter.
"""
import json
import math
import struct
import warnings
import numpy as np
from scipy.spatial.transform import Rotation

AXIS = [0, 2, 1]


def point(xyz):
    return np.asarray(xyz, dtype=float)[AXIS] * .01


def direction(xyz):
    return np.asarray(xyz, dtype=float)[AXIS]


def rotation(xyzw):
    return Rotation.from_quat(xyzw).as_matrix()[AXIS][:, AXIS]


def degrees(matrix):
    with warnings.catch_warnings():
        warnings.filterwarnings("ignore", message="Gimbal lock detected.*")
        # Schwartz stores angles as XYZ and applies Z, X, Y.
        e = Rotation.from_matrix(matrix).as_euler("YXZ", degrees=True)
    return e[[1, 0, 2]]


def camera(pos, forward, vfov):
    x, y, z = forward
    return [*pos, math.atan2(x, -z), math.atan2(y, math.hypot(x, z)), vfov]


def normalize(v):
    return v / np.maximum(1.e-12, np.linalg.norm(v, axis=-1, keepdims=True))


def glb_primitives(path):
    raw = path.read_bytes()
    magic, version, size, n, kind = struct.unpack_from("<4sIII4s", raw)
    if magic != b"glTF" or version != 2 or size != len(raw) or kind != b"JSON":
        raise ValueError(f"{path} is not a binary glTF 2 file")
    doc = json.loads(raw[20:20+n])
    base = 28+n
    if len(doc["meshes"]) != 1 or any(k in doc["nodes"][0] for k in ("matrix","rotation","translation","scale")):
        raise ValueError(f"{path} must have one mesh and identity node transform")

    def get(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        offset = base + view.get("byteOffset", 0) + a.get("byteOffset", 0)
        dtype = np.dtype({5121:"u1",5123:"<u2",5125:"<u4",5126:"<f4"}[a["componentType"]])
        components = {"SCALAR":1,"VEC2":2,"VEC3":3,"VEC4":4}[a["type"]]
        stride = view.get("byteStride", components*dtype.itemsize)
        if "sparse" in a or view.get("buffer", 0):
            raise ValueError("Convert to uncompressed float attributes before import")
        value=np.ndarray((a["count"],components), dtype, raw, offset, (stride,dtype.itemsize))
        if a.get("normalized"):
            return value.astype(float)/np.iinfo(dtype).max
        return value
    for prim in doc["meshes"][0]["primitives"]:
        if prim.get("mode", 4) != 4:
            raise ValueError("Expected triangle list")
        attrib = {k:get(i) for k,i in prim["attributes"].items()}
        yield attrib, get(prim["indices"]).reshape(-1, 3), prim.get("material", 0)


def vertices(attr, indices, material, sign=(1.,1.,1.), tangent_sign=-1):
    """Preserve both UV sets, a signed tangent angle and the material slot."""
    reflection = np.prod(sign)
    p = attr["POSITION"]*sign
    n = normalize(attr["NORMAL"]*sign)
    u = normalize(np.cross(np.where(abs(n[:,2:]) < .95,[0,0,1],[0,1,0]), n))
    t = attr["TANGENT"]
    local = t[:,:3]*sign
    angle = np.arctan2(np.sum(np.cross(n,u)*local,axis=1), np.sum(u*local,axis=1))
    value = (4.+angle)*t[:,3]*reflection*tangent_sign
    uv = attr["TEXCOORD_0"]
    uv1 = attr.get("TEXCOORD_1",uv)
    v = np.column_stack((p,n,uv,uv1,value,np.full(len(n),32+material)))
    winding = indices[:,::-1] if reflection < 0 else indices
    return v.astype("<f4"), winding.astype("<u4")


def box(center, half, uv_scale=1.):
    # Top projects XZ directly, making the street's UV1 a single island.
    points, normals, tangents, texcoords, triangles = [], [], [], [], []
    for axis in range(3):
        for side in (-1, 1):
            n = np.eye(3)[axis]*side
            u, v = np.delete(np.eye(3),axis,axis=0)
            s = np.dot(np.cross(u,v),n)
            i = len(points)
            face = np.array([[0,1,2],[0,2,3]])
            triangles.extend(i+(face if s > 0 else face[:,::-1]))
            for a,b in [(0,0),(1,0),(1,1),(0,1)]:
                points.append(center+half*(n+u*(2*a-1)+v*(2*b-1)))
                normals.append(n)
                texcoords.append((a,b))
                tangents.append([*u,-s])
    return {"POSITION":np.array(points), "NORMAL":np.array(normals), "TANGENT":np.array(tangents),
            "TEXCOORD_0":np.array(texcoords)*uv_scale,"TEXCOORD_1":np.array(texcoords)},np.array(triangles)


def actor(identifier, kind, pos, angles=(0,0,0), size=(1,1,1), color=(1,1,1),
          flags=0, energy=0., radius=1.):
    row = np.zeros(32,dtype="<f4")
    row[:21] = [identifier,kind,flags,*pos,*angles,*size,*color,.5,0,energy,-1,0,1]
    row[27] = radius
    return row


class World:
    def __init__(self):
        self.items, self.meshes = [], {}
        self.settings = [3.,0.,42.,15.,7.6,0.,1.,.0039,59.,0.,.64,.71,-.23,1.11,1.095,.25,
                         .27,1.18,.87,.28,0.,0.,0.,2000.,16.,4.7,6.6,1.,.85,.95,1.,.31,
                         .045,.32,.37,26.,0.,0.,0.,0.]
        self.cameras = []

    def mesh(self, name, create):
        if name not in self.meshes:
            v,ix = create()
            self.meshes[name] = (100+len(self.meshes),np.asarray(v,"<f4"),np.asarray(ix,"<u4"))
        return self.meshes[name]

    def write(self, dest):
        if len(self.items)>4096 or len(self.meshes)>256:
            raise ValueError("Scene exceeds the SCWORLD v1 resident limits")
        with dest.open("wb") as out:
            out.write(struct.pack("<8s3I40f6f", b"SCWORLD\x01",len(self.items),0,len(self.meshes),
                                  *self.settings,*self.cameras[0]))
            out.write(np.asarray(self.items, "<f4").tobytes())
            for _,verts,ix in self.meshes.values():
                if verts.shape[1]!=12 or ix.size%3 or np.max(ix)>=len(verts):
                    raise ValueError("Malformed triangles")
                out.write(struct.pack("<II",len(verts),ix.size))
                out.write(verts.tobytes())
                out.write(ix.tobytes())
        if dest.stat().st_size>64<<20:
            raise ValueError("Level exceeds the 64 MiB runtime budget")
