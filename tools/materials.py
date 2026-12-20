"""Compile a bounded JSON material DAG to the two geometry shader dialects."""
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
import hashlib
import json
import os
import tempfile
import re

MAX_BYTES = 64 * 1024
MAX_SHADER_BYTES = 128 * 1024
MAX_NODES = 192
MAX_DEPTH = 64
SOURCES = {
    # Dimension, GLSL spelling, WGSL spelling.
    "uv": (2, "st", "v.uv"), "world": (3, "p", "v.world"),
    "normal": (3, "n", "n"), "vertex": (3, "vertexColor", "v.tint"),
    "tint": (3, "colorId.rgb", "v.tintID.rgb"), "base": (3, "base", "base"),
    "roughness": (1, "surface.x", "v.surface.x"),
    "metallic": (1, "surface.y", "v.surface.y"),
    "emission": (1, "surface.z", "v.surface.z"),
}
OUTPUTS = {"base": (3, "base"), "roughness": (1, "rough"), "metallic": (1, "metal"),
           "emission": (1, "glow"), "ao": (1, "ao"), "height": (1, None)}
LAYERS = {"coat": 1, "coatRoughness": 1, "anisotropy": 1, "direction": 1,
          "wetness": 1, "dirt": 1, "dirtColor": 3, "detailNormal": 2}
OUTPUTS.update({name: (size, None) for name, size in LAYERS.items()})
ARITY = {
    "heightBlend": 4,
    "add": 2, "sub": 2, "mul": 2, "div": 2, "min": 2, "max": 2, "dot": 2,
    "mix": 3, "smoothstep": 3, "sin": 1, "abs": 1, "fract": 1, "floor": 1,
    "length": 1, "saturate": 1, "linear": 1, "srgb": 1,
    "stripe": 2, "noise": 1, "width": 1, "vec2": 2, "vec3": 3,
}
NAME = r"[A-Za-z][A-Za-z0-9_]{0,39}"


@dataclass(frozen=True, eq=False)
class Expr:
    size: int
    op: str
    args: tuple
    sources: frozenset
    data: object = None

    def gradients(self, path):
        bad = self.sources & {"normal", "vertex", "base"}
        if bad:
            raise ValueError(f"{path} cannot differentiate {sorted(bad)[0]}. Use uv or world coordinates.")


def number(value):
    # Preserve the JSON exponent until the literal can be attributed to a node.
    # A host float would silently turn a token like 1e-400 into an allowed zero.
    if type(value) is Decimal:
        magnitude = value.copy_abs()
        valid = value.is_zero() or Decimal("1e-20") <= magnitude <= 65504
    else:
        valid = type(value) in (int, float) and (value == 0 or 1e-20 <= abs(value) <= 65504)
    if not valid:
        raise ValueError("expected a finite number, zero or magnitude 1e-20 through 65504")
    return float(value)


def parse(doc):
    """Validate all declarations, even those discarded by specialization."""
    if not isinstance(doc, dict) or set(doc) != {"version", "nodes", "styles"}:
        raise ValueError("expected version, nodes and styles")
    if type(doc["version"]) is not int or doc["version"] != 1:
        raise ValueError("expected material graph version 1")
    nodes, styles = doc["nodes"], doc["styles"]
    if not isinstance(nodes, dict):
        raise ValueError("nodes must be an object")
    if not isinstance(styles, dict) or not styles:
        raise ValueError("styles must be a nonempty object")
    for index, name in enumerate(nodes):
        if not isinstance(name, str) or not re.fullmatch(NAME, name) or name in SOURCES:
            raise ValueError(f"invalid or reserved node name {name!r}")
        if index >= MAX_NODES:
            raise ValueError(f"nodes.{name} exceeds the limit of {MAX_NODES} declarations")
    known = {key: Expr(row[0], "input", (), frozenset({key}), key) for key, row in SOURCES.items()}
    active, depth = [], {}
    dependencies = {name: set() for name in nodes}
    roots = set()

    def node(name):
        if name in known:
            return known[name]
        if name in active:
            raise ValueError("cycle " + " -> ".join(active[active.index(name):] + [name]))
        if name not in nodes:
            raise ValueError(f"unknown node {name!r}")
        if len(active) >= MAX_DEPTH:
            raise ValueError(f"exceeded {MAX_DEPTH} levels of dependencies at {name}")
        active.append(name)
        try:
            spec = nodes[name]
            if isinstance(spec, list) and spec and isinstance(spec[0], str):
                op, *args = spec
                if op not in ARITY:
                    raise ValueError(f"unknown operation {op!r}")
                if len(args) != ARITY[op]:
                    raise ValueError(f"{op} expects {ARITY[op]} arguments")
                expr = operation(op, tuple(ref(a) for a in args))
            else:
                expr = ref(spec)
            depth[name] = 1 + max((depth[ref] for ref in dependencies[name]), default=0)
            if depth[name] > MAX_DEPTH:
                raise ValueError(f"exceeded {MAX_DEPTH} levels of dependencies")
            known[name] = expr
            return expr
        except ValueError as exc:
            if len(active) == 1:
                raise
            raise ValueError(f"nodes.{name} — {exc}") from None
        finally:
            active.pop()

    def ref(value):
        if isinstance(value, str):
            match = re.fullmatch(f"({NAME})(?:\\.([xyz]{{1,3}}))?", value)
            if not match:
                raise ValueError(f"invalid node reference {value!r}")
            if match[1] in nodes:
                (dependencies[active[-1]] if active else roots).add(match[1])
            expr = node(match[1])
            axes = match[2]
            if not axes:
                return expr
            if expr.size == 1 or any(c not in "xyz"[:expr.size] for c in axes):
                raise ValueError(f"invalid component selection {value!r}")
            return Expr(len(axes), "field", (expr,), expr.sources, axes)
        if isinstance(value, list):
            if len(value) not in (2, 3):
                raise ValueError("expected a number, vec2, vec3 or a named node")
            values = tuple(number(x) for x in value)
        else:
            values = (number(value),)
        return Expr(len(values), "literal", (), frozenset(), values)

    for name in nodes:
        try:
            node(name)
        except ValueError as exc:
            raise ValueError(f"nodes.{name} — {exc}") from None
    outputs = {}
    for key in sorted(styles):
        if not re.fullmatch(r"1[6-9]|2[0-9]|3[01]", key):
            raise ValueError(f"styles.{key!r} must use a style ID from 16 through 31")
        fields = styles[key]
        if not isinstance(fields, dict) or not fields:
            raise ValueError(f"styles.{key} needs at least one output")
        if extra := fields.keys() - OUTPUTS.keys():
            raise ValueError(f"styles.{key} has unknown output {sorted(extra)[0]!r}")
        outputs[key] = {}
        for label in sorted(fields):
            try:
                expr = ref(fields[label])
                if expr.size != OUTPUTS[label][0]:
                    raise ValueError("expected " + {1: "a scalar", 2: "vec2", 3: "vec3"}[OUTPUTS[label][0]])
                if label in ("height", "detailNormal"):
                    expr.gradients(label)
                outputs[key][label] = expr
            except ValueError as exc:
                raise ValueError(f"styles.{key}.{label} — {exc}") from None
    # Count named aliases individually, even when they resolve to the same input.
    used = set()
    while roots:
        key = roots.pop()
        used.add(key)
        roots.update(dependencies[key] - used)
    return outputs, len(used)


def operation(op, args):
    sizes = [a.size for a in args]
    width = max(sizes)
    if op in ("stripe", "noise", "width"):
        args[0].gradients(op)
    if op in ("vec2", "vec3"):
        if width != 1:
            raise ValueError(f"{op} requires scalar components")
        width = len(args)
    elif op in ("dot", "length"):
        if width == 1 or min(sizes) != width:
            raise ValueError(f"{op} requires equally sized vectors")
        width = 1
    elif op == "heightBlend":
        if width != 1:
            raise ValueError("heightBlend requires four scalar arguments")
    elif op == "mix":
        if sizes[0] != sizes[1] or sizes[2] != 1:
            raise ValueError("mix requires matching endpoints and a scalar weight")
    elif op == "smoothstep":
        if any(a.op != "literal" or a.size != 1 for a in args[:2]):
            raise ValueError("smoothstep needs two constant scalar edges")
        a, b = [v.data[0] for v in args[:2]]
        if b - a <= 1e-6 * max(1, abs(a), abs(b)):
            raise ValueError("smoothstep edges must increase and stay distinct at float precision")
    elif op == "div":
        if args[1].size != 1 or args[1].op != "literal" or args[1].data[0] == 0:
            raise ValueError("div needs a nonzero constant scalar denominator")
    elif op == "noise":
        if width != 2:
            raise ValueError("noise needs vec2 coordinates")
        width = 1
    elif op == "stripe":
        if width != 1 or args[1].op != "literal" or not 0 <= args[1].data[0] <= 1:
            raise ValueError("stripe needs a scalar coordinate and constant duty in [0,1]")
    elif op in ("linear", "srgb"):
        if width != 3:
            raise ValueError(f"{op} needs a vec3 colour")
    elif any(s not in (1, width) for s in sizes):
        raise ValueError(f"{op} cannot combine vec2 and vec3")
    return Expr(width, op, args, frozenset().union(*(a.sources for a in args)))


class Emitter:
    """Emit shared local values once. Evaluate offsets only along filtered paths."""
    def __init__(self, wgsl):
        self.wgsl = wgsl
        self.types = ("", "f32", "vec2f", "vec3f") if wgsl else ("", "float", "vec2", "vec3")
        self.used = set()
        self.uv_gradients = False

    def splat(self, size, value):
        return value if size == 1 else f"{self.types[size]}({value})"

    def let(self, size, rhs):
        name = f"mg{len(self.lines)}"
        prefix = f"let {name}: {self.types[size]}" if self.wgsl else f"{self.types[size]} {name}"
        self.lines.append(f"        {prefix} = {rhs};")
        return name

    def clamp(self, size, value, low="0.0", high="1.0"):
        return f"clamp({value},{self.splat(size,low)},{self.splat(size,high)})"

    def sample(self, expr, axis=""):
        if not expr.sources & {"uv", "world"}:
            axis = ""
        key = expr, axis
        if key not in self.cache:
            self.used.add(expr)
            self.cache[key] = self.emit(expr, axis)
        return self.cache[key]

    def footprint(self, expr):
        if expr not in self.widths:
            a = self.sample(expr)
            x, y = self.sample(expr, "x"), self.sample(expr, "y")
            self.widths[expr] = self.let(expr.size, f"abs({x}-{a})+abs({y}-{a})")
        return self.widths[expr]

    def emit(self, expr, axis):
        op, dim = expr.op, expr.size
        if op == "input":
            text = SOURCES[expr.data][2 if self.wgsl else 1]
            if axis:
                sign = "-" if axis == "y" and self.wgsl else "+"
                if expr.data == "uv":
                    self.uv_gradients = True
                    delta = "st" + axis if self.wgsl else "mgUV" + axis
                else:
                    delta = "d" + axis
                return f"({text}{sign}{delta})"
            return text
        if op == "literal":
            # Parenthesize negative scalars so subtraction never forms '--'.
            value = ",".join(repr(x) for x in expr.data)
            return f"({value})" if dim == 1 else self.splat(dim, value)
        values = [self.sample(a, axis) for a in expr.args]
        arg = values[0]
        if op == "field":
            return f"{arg}.{expr.data}"
        if op in ("add", "sub", "mul", "div", "min", "max", "smoothstep"):
            values = [self.splat(dim, v) if a.size == 1 else v for a, v in zip(expr.args, values)]
        params = ",".join(values)
        if op in ("add", "sub", "mul", "div"):
            symbol = {"add": "+", "sub": "-", "mul": "*", "div": "/"}[op]
            result = symbol.join(values)
        elif op == "heightBlend":
            # Bias the odds of coverage by relative height. The endpoints
            # remain exact and equal heights always reproduce the mask.
            mask, low, high, gain = [self.let(1, self.clamp(1, v)) for v in values]
            top = self.let(1, f"{mask}*exp2(4.0*{gain}*({high}-{low}))")
            result = f"{top}/(1.0-{mask}+{top})"
        elif op in ("vec2", "vec3"):
            result = self.splat(dim, params)
        elif op == "saturate":
            result = self.clamp(dim, arg)
        elif op == "linear":
            result = ("linearize" if self.wgsl else "toLinear") + "(" + self.clamp(3, arg) + ")"
        elif op == "srgb":
            c = self.let(3, self.clamp(3, arg))
            gamma = self.splat(3, "1.0/2.4")
            edge = self.splat(3, "0.0031308")
            result = f"mix(12.92*{c},1.055*pow({c},{gamma})-0.055,step({edge},{c}))"
        elif op == "width":
            return self.footprint(expr.args[0])
        elif op == "noise":
            w = self.footprint(expr.args[0])
            fn = "valueNoise" if self.wgsl else "noise"
            result = f"mix({fn}({arg}),0.5,smoothstep(0.35,1.5,max({w}.x,{w}.y)))"
        elif op == "stripe":
            # Integrate a periodic pulse over the projected pixel interval.
            w = self.let(1, f"clamp({self.footprint(expr.args[0])},0.00025,1.0)")
            duty = values[1]
            ends = self.let(2, f"fract({arg})+{self.types[2]}(-0.5,0.5)*{w}")
            area = self.let(2, f"floor({ends})*{duty}+min(fract({ends}),{self.splat(2,duty)})")
            result = self.clamp(1, f"({area}.y-{area}.x)/{w}")
        else:
            result = f"{op}({params})"
        if op in ("add", "sub", "mul", "div", "mix", "dot", "length"):
            result = self.clamp(dim, result, "-1.0e6", "1.0e6")
        return self.let(dim, result)

    def style(self, key, outputs):
        self.lines, self.cache, self.widths = [], {}, {}
        cond = f"    if v.style == {key}.0 {{" if self.wgsl else f"    }} else if(style == {key}.0) {{"
        self.lines.append(cond)
        # Capture the original surface inputs before mutating any outputs.
        args = {k: self.let(v.size, self.sample(v)) for k, v in outputs.items()}
        if "height" in outputs:
            h, h0 = outputs["height"], args["height"]
            x, y = self.sample(h, "x"), self.sample(h, "y")
            sx = self.let(1, self.clamp(1, f"{x}-{h0}", "-1.0", "1.0"))
            sy = self.let(1, self.clamp(1, f"{y}-{h0}", "-1.0", "1.0"))
            dy = "(-dy)" if self.wgsl else "dy"
            det = self.let(1, f"dot(n,cross(dx,{dy}))")
            slope = self.let(3, f"(cross({dy},n)*{sx}+cross(n,dx)*{sy})*(sign({det})/max(abs({det}),1.e-10))")
            unit = "safeUnit" if self.wgsl else "unit"
            self.lines.append(f"        n = {unit}(n-{slope}/max(1.0,length({slope})*0.5));")
        for label, rhs in args.items():
            dim, target = OUTPUTS[label]
            if target:
                value = self.clamp(dim, rhs, high="255.0" if label == "emission" else "1.0")
                self.lines.append(f"        {target} = {value};")
        if args.keys() & LAYERS.keys():
            self.uv_gradients = True
            opt = ",".join(args.get(k, default) for k, default in (
                ("coat", "0.0"), ("coatRoughness", "0.2"), ("anisotropy", "0.0"),
                ("direction", "0.0")))
            suffix = "f" if self.wgsl else ""
            spread = "0.0"
            if "detailNormal" in args:
                gradient = self.footprint(outputs["detailNormal"])
                spread = self.let(1, f"min(0.08,0.25*dot({gradient},{gradient}))")
            fields = [
                f"vec4{suffix}({opt})", args.get("wetness", "0.0"), args.get("dirt", "0.0"),
                args.get("dirtColor", f"vec3{suffix}(0.20,0.145,0.105)"),
                args.get("detailNormal", f"vec2{suffix}(0.0)"), spread, "dx", "dy",
                "stx" if self.wgsl else "mgUVx", "sty" if self.wgsl else "mgUVy",
                *[("&" if self.wgsl else "") + name for name in ("n", "base", "rough", "metal")],
            ]
            output = "layerData" if self.wgsl else "irradiance"
            self.lines.append(f"        {output} = graphLayer({','.join(fields)});")
        return "\n".join(self.lines)


@dataclass
class MaterialGraph:
    glsl: str
    wgsl: str
    flags: set
    report: dict

    def stage(self, target):
        # The digest also isolates concurrent native and Wasm Cargo products.
        folder = target / "material-graphs"
        folder.mkdir(parents=True, exist_ok=True)
        path = folder / (self.report["sha256"] + ".glsl")
        if not path.is_file() or path.read_bytes() != self.glsl.encode():
            with tempfile.NamedTemporaryFile(dir=folder, delete=False) as temp:
                temp.write(self.glsl.encode())
            try:
                os.replace(temp.name, path)
            finally:
                if os.path.exists(temp.name):
                    os.unlink(temp.name)
        return path


def compile_graph(doc):
    styles, used = parse(doc)
    gl, wg = Emitter(False), Emitter(True)
    # Check each complete branch, including separators and the GLSL prefix.
    # Shader tokens are generated ASCII. Report the style and its graph roots.
    glsl = wgsl = prefix = ""
    for key, outputs in styles.items():
        glsl += "\n" + gl.style(key, outputs)
        wgsl += ("\n" if wgsl else "") + wg.style(key, outputs) + "\n    } else"
        prefix = "vec2 mgUVx=dFdx(st),mgUVy=dFdy(st);" if gl.uv_gradients else ""
        for language, size in (("GLSL", len(prefix) + len(glsl)), ("WGSL", len(wgsl))):
            if size > MAX_SHADER_BYTES:
                refs = {v.partition(".")[0] for v in doc["styles"][key].values() if isinstance(v, str)}
                roots = " ".join(f"nodes.{n}" for n in sorted(refs & doc["nodes"].keys()))
                raise ValueError(f"styles.{key} {roots} — expanded {language} exceeds 128 KiB per shader")
    glsl = prefix + glsl
    flags = {"material_graph"}
    if any(fields.keys() & LAYERS.keys() for fields in styles.values()):
        flags.update({"material_layers", "mesh_dx", "mesh_uv"})
    inputs = set().union(*(expr.sources for expr in wg.used))
    if "uv" in inputs:
        flags.add("mesh_uv")
    if "world" in inputs or any("height" in fields for fields in styles.values()):
        flags.add("mesh_dx")
    if any(expr.op == "noise" for expr in wg.used):
        flags.add("value_noise")
    digest = hashlib.sha256((glsl + "\0" + wgsl).encode()).hexdigest()
    report = {"styles": list(map(int, styles)), "nodes": len(doc["nodes"]),
              "used": used, "sha256": digest,
              "glsl_bytes": len(glsl), "wgsl_bytes": len(wgsl)}
    return MaterialGraph(glsl, wgsl, flags, report)


def load(path, *, select=None):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"duplicate key {key!r}")
            result[key] = value
        return result

    try:
        if not path.is_file():
            raise ValueError("expected a material graph file")
        with path.open("rb") as src:
            raw = src.read(MAX_BYTES + 1)
        if len(raw) > MAX_BYTES:
            raise ValueError("material graph exceeds 64 KiB")
        document = json.loads(raw.decode("utf-8"), object_pairs_hook=unique, parse_float=Decimal)
        full = compile_graph(document)
        return select(document, full) if select else full
    except (ValueError, RecursionError, InvalidOperation) as exc:
        raise ValueError(f"{path} — {exc}") from None
