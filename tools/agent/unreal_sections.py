"""Join the original LOD sections when Unreal merges them by material.

Unreal can concatenate vertices from several sections in one glTF primitive
but leave only the final section's indices at the beginning of its buffer.
The corresponding accessor count still includes *all* triangles. Read the
section-local indices from the editor, verify the exported vertex ordering
and rebuild the complete merged stream. Never guess a mapping or clamp IDs.
"""

import math
import struct


def normalise_padding(doc, binary):
    """Clear UE's variable alignment bytes, never bytes owned by a bufferView.

    A tight unsigned-byte index stream can end mid-word. In that case the
    editor may emit stale data in the gap before the next 4-byte boundary.
    Skip compressed streams with their own offsets and preserve custom chunks.
    """
    if len(binary) < 8 or binary[4:8] != b"BIN\0":
        return binary
    if any("meshopt_compression" in x for x in doc.get("extensionsUsed", [])):
        return binary
    size, = struct.unpack_from("<I", binary)
    if size > len(binary) - 8:
        raise ValueError("Truncated GLB binary chunk")
    spans = sorted((v.get("byteOffset", 0), v["byteLength"])
                   for v in doc.get("bufferViews", []) if v.get("buffer", 0) == 0)
    # The chunk itself is aligned too. Only touch exact 1–3 byte gaps.
    spans.append((size, 0))
    out = None
    end = 0
    for start, length in spans:
        if start < 0 or length < 0 or start + length > size:
            raise ValueError("GLB buffer view outside BIN chunk")
        if end < start and start == end + (-end % 4) and any(binary[8+end:8+start]):
            if out is None:
                out = bytearray(binary)
            out[8+end:8+start] = bytes(start-end)
        end = max(end, start + length)
    return bytes(out) if out is not None else binary


def restore_sections(doc, primitives, body, slots, section):
    """Repair the BIN chunk in place, retaining every normal, UV and tangent."""
    if len(slots) <= len(primitives):
        return 0
    repaired = 0

    def stream(index, kind, types):
        accessor = doc["accessors"][index]
        view = doc["bufferViews"][accessor["bufferView"]]
        start = accessor.get("byteOffset", 0)
        base = view.get("byteOffset", 0)
        count = accessor["count"]
        component = accessor["componentType"]
        if (
            accessor["type"] != kind
            or component not in types
            or "sparse" in accessor
            or view.get("buffer", 0) != 0
            or count <= 0
        ):
            raise ValueError("Unsupported merged section accessor")
        fmt = struct.Struct("<" + types[component])
        stride = view.get("byteStride", fmt.size)
        last = start + (count - 1) * stride + fmt.size
        if (
            base < 0
            or start < 0
            or stride < fmt.size
            or last > view["byteLength"]
            or base + last > len(body)
        ):
            raise ValueError("Invalid merged section buffer range")
        return base + start, stride, count, fmt

    groups = {}
    for i, slot in enumerate(slots):
        groups.setdefault(slot, []).append(i)
    for index, prim in enumerate(primitives):
        ids = groups.pop(prim.get("material", index), None)
        if not ids:
            raise ValueError("Material assignments do not match the section table")
        if len(ids) == 1:
            continue
        p, ps, nv, point = stream(prim["attributes"]["POSITION"], "VEC3", {5126: "fff"})
        t, ts, ni, face = stream(prim["indices"], "SCALAR", {5121: "B", 5123: "H", 5125: "I"})
        vertex, write = 0, 0
        for i in ids:
            positions, triangles = section(i)
            if (
                not positions
                or not triangles
                or len(triangles) % 3
                or vertex + len(positions) > nv
                or write + len(triangles) > ni
            ):
                raise ValueError("Merged mesh section lengths differ")
            for j, v in enumerate(positions):
                actual = point.unpack_from(body, p + (vertex + j) * ps)
                expected = v.x * 0.01, v.z * 0.01, v.y * 0.01
                if any(
                    not math.isclose(a, b, rel_tol=2e-6, abs_tol=2e-6)
                    for a, b in zip(actual, expected)
                ):
                    raise ValueError("Unexpected merged mesh vertex order")
            for k in triangles:
                if not 0 <= k < len(positions):
                    raise ValueError("Invalid source triangle index")
                face.pack_into(body, t + write * ts, vertex + k)
                write += 1
            vertex += len(positions)
        if (vertex, write) != (nv, ni):
            raise ValueError("Merged section count does not cover the exported primitive")
        repaired += 1
    if groups:
        raise ValueError("Some source sections have no corresponding primitive")
    return repaired
