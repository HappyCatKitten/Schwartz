"""Small CPU evaluator for static UE material inputs. Runs under NullRHI.

The editor reads its own expression objects. Only validated numeric operations
and uncompressed image data enter the evaluator. No Python from assets is run.
"""
from array import array
import math
import struct
import zlib


MAX_NODES = 128
MAX_DEPTH = 48
MAX_IMAGES = 8
MAX_IMAGE_BYTES = 128 * 1024**2
MAX_BAKE_EDGE = 512
MAX_PIXEL_OPS = 12_000_000


class Gap(ValueError):
    """Report a channel the converter cannot represent faithfully."""

    def __init__(self, message, status="unsupported"):
        super().__init__(message)
        self.status = status


def finite(values):
    if not 1 <= len(values) <= 4 or any(type(x) not in (int, float)
                                       or not (abs(x) <= 65504) for x in values):
        raise Gap("Expected one to four finite components in the half-float range")
    return tuple(map(float, values))


def expand(values, n):
    if len(values) == n:
        return values
    if len(values) == 1:
        return values * n
    raise Gap(f"Cannot combine {len(values)} components and {n}")


def operation(op, args, data=None):
    if op == "mask":
        return tuple(args[0][i] for i in data)
    if op == "append":
        return args[0] + args[1]
    if op == "normalize":
        size = math.sqrt(sum(x*x for x in args[0]))
        if size < 1e-8:
            raise Gap("Cannot normalize a zero vector")
        return tuple(x/size for x in args[0])
    if op == "inverse":
        return tuple(1-x for x in args[0])
    if op == "saturate":
        return tuple(max(0, min(1, x)) for x in args[0])
    width = max(map(len, args))
    a, b, *rest = (expand(v, width) for v in args)
    if op == "lerp":
        return tuple(x + (y-x)*t for x, y, t in zip(a, b, rest[0]))
    if op == "add":
        return tuple(x+y for x, y in zip(a, b))
    if op == "sub":
        return tuple(x-y for x, y in zip(a, b))
    if op == "mul":
        return tuple(x*y for x, y in zip(a, b))
    if op == "div":
        if any(abs(v) < 1e-8 for v in b):
            raise Gap("Division by zero or a near-zero denominator")
        return tuple(x/y for x, y in zip(a, b))
    raise Gap(f"Unknown operation {op}")


class Expr:
    """One typed expression. Identity keys keep repeated dependencies shared."""

    def __init__(self, op, width, inputs=(), data=None):
        self.op, self.width, self.inputs, self.data = op, width, inputs, data


def literal(*values):
    return Expr("literal", len(values), data=finite(values))


def combine(op, inputs, data=None):
    widths = [v.width for v in inputs]
    width = max(widths)
    if op == "mask":
        if not data or max(data) >= width:
            raise Gap("Component mask selects a missing channel")
        width = len(data)
    elif op == "append":
        width = sum(widths)
        if width > 4:
            raise Gap("Append exceeds four components")
    elif any(x not in (1, width) for x in widths):
        raise Gap(f"Incompatible {op} dimensions {widths}")
    if all(v.op == "literal" for v in inputs):
        return literal(*operation(op, [v.data for v in inputs], data))
    return Expr(op, width, inputs, data)


def select(value, pin):
    pin = pin.upper()
    if not pin or pin == "NONE":
        pin = "RGB" if value.width == 4 else ""
    if not pin or pin == "RGBA"[:value.width]:
        return value
    if not all(c in "RGBA" for c in pin) or len(pin) > 4:
        raise Gap(f"Unsupported output pin {pin!r}")
    return combine("mask", [value], tuple("RGBA".index(c) for c in pin))


def affine(expr):
    """Extract one UV set, scale and offset with no projective or dynamic dependency."""
    if expr.op == "uv":
        return expr.data
    if expr.op in ("add", "sub", "mul", "div"):
        a, b = expr.inputs
        reverse = a.op == "literal"
        other, const = (b, a) if reverse else (a, b)
        if const.op == "literal" and not (expr.op == "div" and reverse):
            index, scale, offset = affine(other)
            factor = expand(const.data, 2)
            if expr.op in ("mul", "div"):
                scale = operation(expr.op, [scale, factor])
            elif reverse and expr.op == "sub":
                scale = tuple(-x for x in scale)
            offset = operation(expr.op, [factor, offset] if reverse else [offset, factor])
            return index, finite(scale), finite(offset)
    raise Gap("UV transform is not a scale and offset of one texture coordinate set")


def reference(uri, transform):
    index, scale, offset = transform
    result = dict(uri=uri)
    if index:
        result["texCoord"] = index
    change = {}
    if scale != (1.0, 1.0):
        change["scale"] = list(scale)
    if offset != (0.0, 0.0):
        change["offset"] = list(offset)
    if change:
        result["extensions"] = dict(KHR_texture_transform=change)
    return result


def code(node):
    return node.get_class().get_name().removeprefix("MaterialExpression")


def path_of(node):
    return str(node.get_path_name())


def dynamic(kind):
    return kind.startswith(("Time", "Panner", "Rotator", "WorldPosition", "ObjectPosition",
                           "Camera", "ActorPosition", "View", "Pixel", "Vertex", "PerInstance",
                           "Sine", "Cosine", "Fresnel", "CollectionParameter", "DynamicParameter",
                           "Scene", "Particle", "LightVector", "ObjectScale", "ScreenPosition"))


class Reader:
    """Adapt MaterialEditingLibrary expressions to a bounded, typed DAG."""

    def __init__(self, editor, get, asset, root, overrides, prop):
        self.api = editor.MaterialEditingLibrary
        self.editor, self.get, self.asset = editor, get, asset
        self.root, self.overrides, self.prop = root, overrides, prop
        self.active, self.memo, self.textures = set(), {}, {}
        self.source = ""

    def read(self):
        pin = getattr(self.editor.MaterialProperty, "MP_" + self.prop)
        expr = self.api.get_material_property_input_node(self.root, pin)
        if not expr:
            return None
        self.source = code(expr)
        channel = str(self.api.get_material_property_input_node_output_name(self.root, pin))
        return select(self.visit(expr), channel)

    def visit(self, node):
        key = path_of(node)
        if key in self.memo:
            return self.memo[key]
        if key in self.active:
            raise Gap(f"Cycle at {code(node)}")
        if len(self.active) >= MAX_DEPTH or len(self.memo) + len(self.active) >= MAX_NODES:
            raise Gap(f"Material exceeds the node or depth budget at {code(node)}")
        self.active.add(key)
        try:
            self.memo[key] = self.expression(node)
            return self.memo[key]
        finally:
            self.active.remove(key)

    def expression(self, node):
        kind = code(node)
        get = self.get
        def value(key, default=None):
            return get(node, key, default)

        def colour(v):
            return [v.r, v.g, v.b, v.a]

        def parameter(key, item):
            if get(item, "use_custom_primitive_data", False):
                raise Gap("Custom primitive data varies by instance", "dynamic")
            field = "texture" if key == "texture" else "default_value"
            name = str(get(item, "parameter_name", ""))
            return self.overrides.get((key, name), get(item, field))

        if kind == "Constant":
            return literal(value("r"))
        if kind == "Constant2Vector":
            return literal(value("r"), value("g"))
        if kind in ("Constant3Vector", "Constant4Vector"):
            return literal(*colour(value("constant"))[:int(kind[8])])
        if kind == "ScalarParameter":
            return literal(parameter("scalar", node))
        if kind == "VectorParameter":
            return literal(*colour(parameter("vector", node)))
        if kind == "TextureCoordinate":
            if value("un_mirror_u", False) or value("un_mirror_v", False):
                raise Gap("Unmirrored UVs require a runtime transform")
            scale = finite([value("u_tiling", 1.0), value("v_tiling", 1.0)])
            return Expr("uv", 2, data=(value("coordinate_index", 0), scale, (0.0, 0.0)))

        children = list(self.api.get_inputs_for_material_expression(self.root, node))
        names = getattr(self.api, "get_input_node_output_names_for_material_expression", None)
        pins = list(names(node)) if names else []

        def input_at(i, default=None):
            if i >= len(children) or not children[i]:
                if default is None:
                    raise Gap(f"{kind} has an unconnected input {i}")
                return literal(default)
            label = str(pins[i]) if i < len(pins) else ""
            return select(self.visit(children[i]), label)

        if kind in ("TextureSample", "TextureSampleParameter2D"):
            coords = affine(input_at(0)) if children and children[0] else (
                value("const_coordinate", 0), (1.0, 1.0), (0.0, 0.0))
            if coords[0] not in (0, 1):
                raise Gap("Only UV0 and UV1 are available")
            target = node
            if len(children) > 1 and children[1]:
                target = children[1]
                if code(target) not in ("TextureObject", "TextureObjectParameter"):
                    raise Gap("Computed texture selection or explicit mip input")
            if any(children[2:]):
                raise Gap("Custom mip and derivative inputs require runtime sampling")
            texture = parameter("texture", target)
            if not isinstance(texture, self.editor.Texture2D):
                raise Gap("Expected a Texture2D sample")
            path = self.asset(texture)
            self.textures[path] = texture
            if len(self.textures) > MAX_IMAGES:
                raise Gap("Material exceeds the texture budget")
            sampler = str(value("sampler_type", "")).upper()
            normal = "NORMAL" in sampler
            return Expr("texture", 4, data=(path, coords, normal))
        arithmetic = {"Multiply": ("mul", 0, 1), "Add": ("add", 0, 1),
                      "Subtract": ("sub", 1, 1), "Divide": ("div", 1, 2),
                      "LinearInterpolate": ("lerp", 0, 1)}
        if kind in arithmetic:
            op, a, b = arithmetic[kind]
            inputs = [input_at(0, value("const_a", a)), input_at(1, value("const_b", b))]
            if op == "lerp":
                inputs.append(input_at(2, value("const_alpha", 0.5)))
            return combine(op, inputs)
        if kind == "ComponentMask":
            mask = tuple(i for i, key in enumerate("rgba") if value(key, False))
            return combine("mask", [input_at(0)], mask)
        if kind == "AppendVector":
            return combine("append", [input_at(0), input_at(1)])
        if kind in ("OneMinus", "Saturate", "Normalize"):
            return combine("inverse" if kind == "OneMinus" else kind.lower(), [input_at(0)])
        if dynamic(kind):
            raise Gap(f"{kind} depends on runtime inputs", "dynamic")
        function = value("material_function")
        suffix = " " + str(self.asset(function)) if function else ""
        raise Gap(f"Unsupported {kind}{suffix}")


def product(expr):
    """Recognize the lossless fast path of samples multiplied by constants."""
    if expr.op == "literal":
        return expr.data, []
    if expr.op == "mul":
        left, right = map(product, expr.inputs)
        if len(left[1]) + len(right[1]) > 2:
            raise Gap("More than two samples require a static bake")
        return finite(operation("mul", [left[0], right[0]])), left[1] + right[1]
    if expr.op == "mask" and expr.inputs[0].op == "texture":
        return (1.0,), [(expr.inputs[0].data, "".join("RGBA"[i] for i in expr.data))]
    if expr.op == "texture":
        return (1.0,), [(expr.data, "RGBA")]
    raise Gap("Requires static evaluation")


def decode(x):
    return x/12.92 if x <= 0.04045 else ((x+0.055)/1.055)**2.4


def encode(x):
    return 12.92*x if x <= 0.0031308 else 1.055*x**(1/2.4)-0.055


LINEAR = tuple(i/255.0 for i in range(256))
SRGB = tuple(map(decode, LINEAR))


class Source:
    """Source bytes from UE's uncompressed TGA exporter, with repeat addressing."""

    def __init__(self, data, srgb, flip_green):
        if len(data) < 18 or len(data) > MAX_IMAGE_BYTES:
            raise Gap("Invalid TGA byte count")
        w, h, bits, flags = struct.unpack_from("<HHBB", data, 12)
        n, start = bits//8, 18+data[0]
        if (data[1] or (data[2], bits) not in ((2, 24), (2, 32), (3, 8))
                or flags & 0xD0 or not 1 <= w <= 8192 or not 1 <= h <= 8192
                or start + w*h*n > len(data)):
            raise Gap("Expected a complete uncompressed grey, RGB or RGBA source")
        self.w, self.h, self.n = w, h, n
        self.top, self.srgb, self.flip = bool(flags & 32), srgb, flip_green
        self.raw = memoryview(data)[start:start+w*h*n]

    def pixel(self, x, y, lut):
        y = y % self.h
        offset = ((y if self.top else self.h-1-y)*self.w + x % self.w)*self.n
        data = self.raw
        if self.n == 1:
            val = lut[data[offset]]
            return val, val, val, 1.0
        return (lut[data[offset+2]], lut[data[offset+1]], lut[data[offset]],
                LINEAR[data[offset+3]] if self.n == 4 else 1.0)

    def sample(self, u, v, normal):
        x, y = u*self.w - 0.5, v*self.h - 0.5
        a, b = math.floor(x), math.floor(y)
        s, t = x-a, y-b
        lut = SRGB if self.srgb and not normal else LINEAR
        p = self.pixel(a, b, lut)
        if s or t:
            q = self.pixel(a+1, b, lut)
            r, k = self.pixel(a, b+1, lut), self.pixel(a+1, b+1, lut)
            p = tuple((1-t)*((1-s)*p[i]+s*q[i])+t*((1-s)*r[i]+s*k[i]) for i in range(4))
        if normal:
            x, y = p[0]*2-1, (p[1]*2-1)*(-1 if self.flip else 1)
            p = (x, y, math.sqrt(max(0.0, 1-x*x-y*y)), p[3])
        return p


def png(w, h, rgba):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag+data))
    header = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    rows = bytearray()
    for i in range(0, len(rgba), w*4):
        rows.append(0)
        rows.extend(rgba[i:i+w*4])
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(rows, 3)) + chunk(b"IEND", b""))


def encode_pixel(kind, values):
    """Convert evaluated linear UE material channels to glTF conventions."""
    if kind == "orm":
        return 1, values[0][0], values[1][0], 1
    if kind == "ao":
        return values[0][0], 1, 1, 1
    color = expand(values[0][:3], 3)
    if kind == "normal":
        x, y, z = operation("normalize", [color])
        if z < 0:
            raise Gap("Back-facing tangent normals cannot fit the packed normal map")
        return (x+1)*0.5, (1-y)*0.5, (z+1)*0.5, 1
    return *color, values[1][0] if len(values) > 1 else 1


def bake(kind, expressions, load, edge=MAX_BAKE_EDGE):
    """Evaluate one property group into a bounded RGBA8 PNG, plus UV and gain."""
    if kind not in ("base", "emission", "normal", "ao", "orm") or not 1 <= edge <= MAX_BAKE_EDGE:
        raise Gap("Invalid static bake request")
    order, seen, coords, images = [], set(), set(), {}
    def visit(expr):
        if expr in seen:
            return
        seen.add(expr)
        if expr.op == "uv":
            raise Gap("Bare UV output does not repeat outside the source tile")
        if expr.op == "texture":
            uri, transform, _ = expr.data
            coords.add(transform)
            images.setdefault(uri, None)
        for arg in expr.inputs:
            visit(arg)
        order.append(expr)
    for expr in expressions:
        visit(expr)
    if len(images) > MAX_IMAGES:
        raise Gap("Too many source images in one bake")
    common = len(coords) <= 1
    if len({uv[0] for uv in coords}) > 1:
        raise Gap("Cannot bake different UV sets into one texture")
    if not common and any(not float(x).is_integer() for _, scale, _ in coords for x in scale):
        raise Gap("Mixed fractional UV scales do not share a repeat period")
    identity = (next(iter(coords))[0] if coords else 0, (1.0, 1.0), (0.0, 0.0))
    transform = next(iter(coords)) if coords and common else identity
    remaining = MAX_IMAGE_BYTES
    for uri in images:
        image = load(uri, remaining)
        remaining -= len(image.raw)
        if remaining < 0:
            raise Gap("Static texture input budget exceeded")
        images[uri] = image
    limit = min(edge, math.isqrt(MAX_PIXEL_OPS // len(order)))
    w = min(limit, max((t.w for t in images.values()), default=1))
    h = min(limit, max((t.h for t in images.values()), default=1))
    if not common:
        w = min(limit, w * max(1, max(abs(int(t[1][0])) for t in coords)))
        h = min(limit, h * max(1, max(abs(int(t[1][1])) for t in coords)))

    pixels, gain = array("f"), 1.0
    values = {e:e.data for e in order if e.op == "literal"}
    steps = [e for e in order if e.op != "literal"]
    for row in range(h):
        y = (row+0.5)/h
        for col in range(w):
            x = (col+0.5)/w
            for expr in steps:
                if expr.op == "texture":
                    uri, (_, scale, offset), normal = expr.data
                    u, v = (x, y) if common else (x*scale[0]+offset[0], y*scale[1]+offset[1])
                    values[expr] = images[uri].sample(u, v, normal)
                else:
                    values[expr] = finite(operation(expr.op, [values[v] for v in expr.inputs], expr.data))
            p = encode_pixel(kind, [values[v] for v in expressions])
            if kind == "emission":
                gain = max(gain, *p[:3])
            pixels.extend(p)
    raw = bytearray(len(pixels))
    for i, x in enumerate(pixels):
        if kind in ("base", "emission") and i % 4 != 3:
            x = encode(x / gain)
        raw[i] = round(max(0.0, min(1.0, x))*255)
    return png(w, h, raw), transform, gain, (w, h)


def source_record(asset, get, obj, root, overrides):
    """Use the same stable package/object keys as meshes[].materials."""
    values = {"scalar": {}, "vector": {}, "texture": {}}
    record = dict(asset=asset(obj), parent=asset(get(obj, "parent")), root=asset(root),
                  overrides=values, properties={})
    for (kind, name), value in sorted(overrides.items()):
        try:
            if kind == "texture":
                v = asset(value)
            elif kind == "vector":
                v = list(finite((value.r, value.g, value.b, value.a)))
            else:
                v = finite((value,))[0]
            values[kind][name] = v
        except (ValueError, TypeError, AttributeError) as exc:
            record.setdefault("invalidOverrides", []).append(dict(kind=kind, name=name, reason=str(exc)))
    return record


def result(node="", status="direct", reason="", images=(), textures=()):
    return dict(node=node, status=status, reason=reason,
                images=sorted(set(images)), textures=sorted(set(textures)))


def image_refs(value):
    if isinstance(value, dict):
        if "uri" in value:
            yield value["uri"]
        for child in value.values():
            yield from image_refs(child)


def direct_terms(expr):
    try:
        return product(expr)
    except Gap:
        return None


def note_approximation(note, reason):
    if note["status"] in ("unsupported", "dynamic"):
        return
    note["status"] = "approximate"
    if reason not in note["reason"]:
        note["reason"] = (note["reason"] + ". " + reason).lstrip(". ")


def validate_mapping(mat, record, warnings):
    """Match the texture order used by asset_convert's shared UV selection."""
    pbr = mat["pbrMetallicRoughness"]
    first = None
    for props, image in (
        (("BASE_COLOR", "OPACITY_MASK"), pbr.get("baseColorTexture")),
        (("ROUGHNESS", "METALLIC"), pbr.get("metallicRoughnessTexture")),
        (("AMBIENT_OCCLUSION",), mat.get("occlusionTexture")),
        (("NORMAL",), mat.get("normalTexture")),
        (("EMISSIVE_COLOR",), mat.get("emissiveTexture")),
        (("BASE_COLOR",), mat.get("extras", {}).get("schwartzBaseProduct", {}).get("multiplierTexture")),
    ):
        if not image:
            continue
        uv = image.get("extensions", {}).get("KHR_texture_transform", {})
        mapping = (uv.get("texCoord", image.get("texCoord", 0)), uv.get("scale", [1, 1]),
                   uv.get("offset", [0, 0]), uv.get("rotation", 0))
        if first is None:
            first = mapping
        elif first != mapping:
            for prop in props:
                note = record["properties"].get(prop)
                if note and image["uri"] in note["images"]:
                    reason = "The runtime uses the first texture's UV mapping for this material"
                    note_approximation(note, reason)
                    warnings.add(f"{record['asset']} {prop}: {reason}")


def repeats(texture, get):
    return all("WRAP" in str(get(texture, axis, "WRAP")).upper() for axis in ("address_x", "address_y"))


class Translator:
    """Map one material to existing glTF lanes and record all fallbacks."""

    def __init__(self, editor, get, asset, owner, root, overrides, record, mat):
        self.editor, self.get, self.asset = editor, get, asset
        self.owner, self.root, self.overrides = owner, root, overrides
        self.key = record["asset"]
        self.notes, self.mat = record["properties"], mat
        self.pbr = mat["pbrMetallicRoughness"]
        self.textures, self.expr = {}, {}

    def warn(self, prop, exc):
        issue = self.notes.setdefault(prop, result())
        issue.update(status=getattr(exc, "status", "unsupported"), reason=str(exc))
        self.owner.warnings.add(f"{self.key} {prop} ({issue['status']}): {exc}")

    def attempt(self, prop, fn):
        try:
            fn()
        except (ValueError, ArithmeticError, RuntimeError, OSError, TypeError, AttributeError) as exc:
            self.warn(prop, exc)

    def read(self, prop):
        reader = Reader(self.editor, self.get, self.asset, self.root, self.overrides, prop)
        try:
            expr = reader.read()
        finally:
            self.textures.update(reader.textures)
            if reader.source:
                self.notes[prop] = result(reader.source, textures=reader.textures)
        if not expr and prop == "BASE_COLOR":
            inline = self.owner.inline_base(self.root)
            if inline is None:
                raise Gap("No readable base colour. Used neutral grey.", "approximate")
            expr = literal(*inline)
            self.mat.setdefault("extras", {})["schwartzInlineBase"] = True
            self.notes[prop] = result("InlineBase")
        if not expr:
            return
        if prop in ("ROUGHNESS", "METALLIC", "AMBIENT_OCCLUSION", "OPACITY_MASK"):
            expr = select(expr, "R")
        elif expr.width == 2:
            raise Gap(f"{prop} requires a scalar or RGB value")
        self.expr[prop] = expr
        if expr.op == "literal":
            self.notes[prop]["status"] = "constant"

    def image(self, prop, sample):
        key, uv, _ = sample
        texture = self.textures[key]
        uri = self.owner.image(texture, prop == "NORMAL")
        if uri not in self.notes[prop]["images"]:
            self.notes[prop]["images"].append(uri)
        if not repeats(texture, self.get):
            reason = "Converted non-repeating texture addressing to repeat"
            note_approximation(self.notes[prop], reason)
            self.owner.warnings.add(f"{self.key} {prop}: {reason}")
        return reference(uri, uv)

    def raster(self, kind, props, exprs):
        def load(key, remaining):
            return self.owner.read_source(self.textures[key], remaining)
        data, transform, gain, (w, h) = bake(kind, exprs, load)
        sources = sorted({key for p in props for key in self.notes[p]["textures"]})
        uri = self.owner.store_bake(self.key, kind, data, sources)
        for prop in props:
            self.notes[prop].update(status="baked", images=[uri],
                                    reason=f"Static {kind} evaluated at {w} × {h}, RGBA8, bilinear repeat")
        return reference(uri, transform), gain

    def colour(self, prop):
        base = prop == "BASE_COLOR"
        mask = self.expr.get("OPACITY_MASK") if base else None
        expr = self.expr.get(prop)
        if expr is None:
            if mask:
                self.warn("OPACITY_MASK", Gap("Cutout needs a readable base colour"))
            return
        direct = direct_terms(expr)
        image = None
        if direct:
            factor, samples = direct
            factor = expand(factor[:3], 3)
            # Retain the renderer's two-sample colour product when both
            # depend on the same UVs and the primary sample is RGB.
            if (len(samples) == 1 and samples[0][1] == "R"
                    and self.owner.grayscale(self.textures[samples[0][0][0]])):
                samples[0] = (samples[0][0], "RGB")
            if len(samples) == 2:
                samples.sort(key=lambda s: (s[1] not in ("RGB", "RGBA"),
                                            not self.get(self.textures[s[0][0]], "srgb", False)))
            if (len(samples) > (2 if base else 1)
                    or samples and samples[0][1] not in ("RGB", "RGBA")
                    or len(samples) == 2 and (samples[0][0][1] != samples[1][0][1]
                                              or samples[1][1] not in ("R","G","B","A","RGB","RGBA"))
                    or any(s[0][2] for s in samples)
                    or samples and any(x < 0 or base and x > 1 for x in factor)):
                direct = None
        if mask is not None:
            channel = direct_terms(mask)
            if mask.op == "literal" and expr.op == "literal":
                self.pbr["baseColorFactor"][3] = min(1.0, max(0.0, mask.data[0]))
            elif (direct and samples and channel and channel[0] == (1.0,)
                    and channel[1] == [(samples[0][0], "A")]):
                self.attempt("OPACITY_MASK", lambda: self.image("OPACITY_MASK", samples[0][0]))
            else:
                # A base image already has alpha. Even a constant authored
                # mask must replace that channel, not multiply it.
                try:
                    image, _ = self.raster("base", [prop, "OPACITY_MASK"], [expr, mask])
                    factor, direct = (1.0,)*3, None
                except (ValueError, ArithmeticError, RuntimeError, OSError, TypeError, AttributeError) as exc:
                    self.warn("OPACITY_MASK", Gap(f"Used base alpha instead of a separate mask. {exc}",
                                                  "approximate"))
        if direct:
            if samples:
                image = self.image(prop, samples[0][0])
            if len(samples) == 2:
                sample, channel = samples[1]
                extra = dict(multiplierTexture=self.image(prop, sample), channel=channel,
                             srgb=bool(self.get(self.textures[sample[0]], "srgb", True)))
                self.mat.setdefault("extras", {})["schwartzBaseProduct"] = extra
        elif not image:
            image, gain = self.raster("base" if base else "emission", [prop], [expr])
            factor = (gain,)*3
        if base:
            self.pbr["baseColorFactor"][:3] = [min(1.0, max(0.0, x)) for x in factor]
            if image:
                self.pbr["baseColorTexture"] = image
        else:
            self.emission(image, factor)

    def emission(self, image, factor):
        gain = max(1.0, *factor)
        self.mat["emissiveFactor"] = [max(0.0, x/gain) for x in factor]
        if gain > 1:
            self.mat.setdefault("extensions", {})["KHR_materials_emissive_strength"] = dict(
                emissiveStrength=gain)
        if image:
            self.mat["emissiveTexture"] = image

    def emissive_input(self):
        try:
            self.read("EMISSIVE_COLOR")
        except Gap as exc:
            if exc.status != "dynamic" or not str(exc).startswith("Sine "):
                raise
            # Keep the existing narrowly recognized time-dependent path.
            extras = {}
            try:
                image, _, factor = self.owner.channel(self.root, self.overrides, "EMISSIVE_COLOR",
                                                       False, extras)
            except ValueError:
                raise exc
            if extras.get("schwartzSineHz") != 1:
                raise exc
            self.mat.setdefault("extras", {}).update(extras)
            self.emission(image, factor)
            images = list(image_refs(image))
            self.notes["EMISSIVE_COLOR"].update(
                status="runtime", reason="Positive half-wave at 1 Hz", images=images,
                textures=[self.owner.sources[i]["asset"] for i in images])

    def single(self, prop, slot, kind):
        expr = self.expr.get(prop)
        if not expr:
            return
        direct = direct_terms(expr)
        pins = ("RGB", "RGBA") if prop == "NORMAL" else ("R",)
        if (direct and len(direct[1]) == 1 and direct[1][0][1] in pins
                and all(v == 1 for v in direct[0])):
            image = self.image(prop, direct[1][0][0])
        else:
            image, _ = self.raster(kind, [prop], [expr])
        self.mat[slot] = image

    def surface_pair(self):
        """Roughness and metallic need the same packed texture and UVs."""
        expressions, bake_props, direct = [], [], []
        for prop, pin, field in (("ROUGHNESS", "G", "roughnessFactor"), ("METALLIC", "B", "metallicFactor")):
            expr = self.expr.get(prop)
            if not expr or expr.op == "literal":
                if expr:
                    self.pbr[field] = min(1.0, max(0.0, expr.data[0]))
                expressions.append(literal(1.0))
                continue
            expressions.append(expr)
            bake_props.append(prop)
            parts = direct_terms(expr)
            if (parts and len(parts[1]) == 1 and parts[1][0][1] == pin
                    and 0 <= parts[0][0] <= 1):
                direct.append((parts[1][0][0], parts[0][0], prop, field))
        if not bake_props:
            return
        if (len(direct) == len(bake_props) and
                (len(direct) == 2 and direct[0][0] == direct[1][0]
                 or len(direct) == 1 and bake_props == ["ROUGHNESS"] and self.pbr["metallicFactor"] == 0)):
            for sample, value, prop, field in direct:
                def apply():
                    self.pbr["metallicRoughnessTexture"] = self.image(prop, sample)
                    self.pbr[field] = value
                self.attempt(prop, apply)
        else:
            try:
                image, _ = self.raster("orm", bake_props, expressions)
            except (ValueError, ArithmeticError, RuntimeError, OSError, TypeError, AttributeError) as exc:
                for prop in bake_props:
                    self.warn(prop, exc)
                return
            self.pbr["metallicRoughnessTexture"] = image
            for prop in bake_props:
                self.pbr[prop.lower()+"Factor"] = 1.0

    def translate(self):
        for prop in ("BASE_COLOR", "NORMAL", "AMBIENT_OCCLUSION", "ROUGHNESS", "METALLIC"):
            self.attempt(prop, lambda: self.read(prop))
        self.attempt("EMISSIVE_COLOR", self.emissive_input)
        if self.mat.get("alphaMode") == "MASK":
            self.attempt("OPACITY_MASK", lambda: self.read("OPACITY_MASK"))
            if "OPACITY_MASK" not in self.notes:
                self.warn("OPACITY_MASK", Gap("Using base image alpha as the cutout", "approximate"))
        self.attempt("BASE_COLOR", lambda: self.colour("BASE_COLOR"))
        self.attempt("EMISSIVE_COLOR", lambda: self.colour("EMISSIVE_COLOR"))
        self.attempt("NORMAL", lambda: self.single("NORMAL", "normalTexture", "normal"))
        self.attempt("AMBIENT_OCCLUSION", lambda: self.single("AMBIENT_OCCLUSION", "occlusionTexture", "ao"))
        self.surface_pair()
