"""CPU-only material-ID and unlit contact sheets from editable Schwartz imports."""

import argparse
import colorsys
import ctypes
from functools import lru_cache
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy.spatial.transform import Rotation


HERE = Path(__file__).resolve().parent
SURFACE = (13, 18, 27)
TEXT = (235, 243, 244)
MUTED = (150, 173, 190)
ACCENT = (112, 228, 194)


def local(root, *parts):
    root = root.resolve()
    target = root.joinpath(*parts).resolve()
    if not target.is_relative_to(root):
        raise ValueError(f"Outside the project directory: {target.name}")
    return target


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def linear(rgb):
    c = np.asarray(rgb, np.float32) / 255
    return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)


def srgb(rgb):
    c = np.clip(rgb, 0, 1)
    return np.rint(255 * np.where(c <= .0031308, 12.92*c, 1.055*c**(1/2.4)-.055)).astype("u1")


def swatch(name):
    """Stable colours across cameras and conversions. Decal IDs use high luminance."""
    hashed = sha256(name.encode("utf-8")).digest()
    h = int.from_bytes(hashed[:2], "big") / 65536
    s, v = (.5, .99) if name.startswith("decal/") else (.42 + .36*hashed[2]/255, .54 + .34*hashed[3]/255)
    return tuple(round(t * 255) for t in colorsys.hsv_to_rgb(h, s, v))


def rgba(path):
    with Image.open(path) as im:
        if max(im.size) > 4096:
            raise ValueError("Exceeded 4096-pixel texture limit")
        return np.asarray(im.convert("RGBA"))


def sample(image, uv, repeat=True):
    """Bilinear top-left sampling of linear colour. Treat scalar planes independently."""
    h, w = image.shape[:2]
    xy = uv * np.array([w, h], np.float32) - .5
    i = np.floor(xy).astype(np.int32)
    f = xy - i.astype("f4")
    j = i + 1
    for p in (i, j):
        if repeat:
            p[:, 0] %= w
            p[:, 1] %= h
        else:
            np.clip(p[:, 0], 0, w-1, out=p[:, 0])
            np.clip(p[:, 1], 0, h-1, out=p[:, 1])
    top = image[i[:, 1], i[:, 0]] * (1-f[:, :1]) + image[i[:, 1], j[:, 0]] * f[:, :1]
    bot = image[j[:, 1], i[:, 0]] * (1-f[:, :1]) + image[j[:, 1], j[:, 0]] * f[:, :1]
    return top * (1-f[:, 1:]) + bot * f[:, 1:]


def rasterizer(tmp):
    """Build the small local C99 projection helper. Never compile data from a project."""
    lib = tmp / "material_raster.so"
    subprocess.run(["cc", "-std=c99", "-O2", "-fPIC", "-shared", str(HERE / "material_raster.c"),
                    "-lm", "-o", str(lib)], check=True)
    fn = ctypes.CDLL(str(lib)).raster
    p, integer = np.ctypeslib.ndpointer, ctypes.c_int
    fn.argtypes = [p("f8", 2, flags="C_CONTIGUOUS"), integer, p("u4", 2, flags="C_CONTIGUOUS"),
                   integer, ctypes.c_double, integer, integer, p("f4", 2, flags="C_CONTIGUOUS"),
                   p("f4", 3, flags="C_CONTIGUOUS"), p("i4", 2, flags="C_CONTIGUOUS"), integer]
    fn.restype = integer
    return fn


def basis(camera):
    eye = np.array(camera["position"], float)
    z = np.asarray(camera["target"]) - eye
    z /= np.linalg.norm(z)
    x = np.cross(z, [0, 1, 0])
    x /= np.linalg.norm(x)
    return eye, np.stack((x, np.cross(x, z), z))


def transform(actor):
    x, y, z = actor.get("rotation", [0] * 3)
    scale = np.array(actor.get("scale", [1] * 3), float)
    if actor.get("mirror_x"):
        scale[0] *= -1
    return Rotation.from_euler("YXZ", [y, x, z], degrees=True).as_matrix() * scale


def views(project, camera, raster, size=(960, 540), only=None):
    """Return ID colours and unlit linear albedo sampled from actual converted assets."""
    doc = read(project / "schwartz.json")
    w, h = size
    eye, frame = basis(camera)
    focal = (.5*h) / np.tan(np.deg2rad(camera["fov"])*.5)
    inv = np.zeros((h, w), "f4")
    uv = np.zeros((h, w, 2), "f4")
    ids = np.full((h, w), -1, "i4")
    surfaces, geometry = [], {}

    def mesh(asset):
        if asset in geometry:
            return geometry[asset]
        folder = local(project, "assets", asset)
        data = read(folder / "asset.json")
        parts = []
        for m in data["meshes"]:
            k = m["material"]
            pane = data.get("transmission", {}).get(str(k))
            with np.load(local(folder, m["file"]), allow_pickle=False) as d:
                v, ix = d["v"], d["ix"]
            if (v.ndim != 2 or v.shape[1] != 12 or not np.isfinite(v).all()
                    or ix.ndim != 2 or ix.shape[1] != 3 or ix.dtype.kind not in "ui"
                    or not 1 <= ix.size <= 6_000_000 or ix.min() < 0 or ix.max() >= len(v)
                    or not np.all(v[:, 11] == 32+k)):
                raise ValueError(f"Invalid surface geometry in {asset}")
            parts.append((len(surfaces), v, np.ascontiguousarray(ix, "u4"), pane is not None))
            surfaces.append((folder, data, k))
        geometry[asset] = parts
        return parts

    def draw(glass=False):
        for actor in doc["actors"]:
            asset = actor["asset"]
            if asset not in doc["assets"] or (only and actor["name"] != only):
                continue
            if actor.get("material") or actor.get("color"):
                raise ValueError("Resolve per-actor overrides before using this import diagnostic")
            linear_transform = frame @ transform(actor)
            origin = frame @ (actor["at"] - eye)
            for slot, verts, ix, pane in mesh(asset):
                if pane != glass:
                    continue
                pos = verts[:, :3] @ linear_transform.T + origin
                if pos[:, 2].max() < .03:
                    continue
                vertices = np.ascontiguousarray(np.column_stack((pos, verts[:, 6:8])), "f8")
                if vertices.shape != (len(verts), 5) or not np.isfinite(vertices).all():
                    raise ValueError("Invalid positions")
                if raster(vertices, len(verts), ix, len(ix), focal, w, h, inv, uv, ids, slot):
                    raise ValueError("Invalid raster input")

    background = linear(SURFACE)
    base = np.broadcast_to(background, (h, w, 3)).copy()
    output = np.full((h, w, 3), SURFACE, "u1")
    counts = {}

    def shade():
        order = np.argsort(ids, axis=None, kind="stable")
        # Process only the pixels belonging to each surface, in bounded batches.
        for slot in np.unique(ids):
            if slot < 0:
                continue
            folder, data, k = surfaces[slot]
            name = data["material_names"][k]
            surf = data["materials"][k]
            lo, hi = np.searchsorted(ids.ravel(), [slot, slot + 1], sorter=order)
            counts[name] = counts.get(name, 0) + int(hi-lo)
            pane = data.get("transmission", {}).get(str(k))
            opacity = pane["opacity"] if pane else 1.0
            tint = np.array(surf[:3], "f4")
            albedo, mask = None, None
            if surf[3] >= 0:
                layer = data["layers"][surf[3]]
                albedo = linear(rgba(local(folder, layer["a"]))[..., :3])
                if int(surf[8]) & 3:
                    mask = rgba(local(folder, layer["c"]))[..., 3:4].astype("f4")/255
            for offset in range(lo, hi, 65536):
                y, x = np.divmod(order[offset:min(hi, offset+65536)], w)
                st = uv[y, x] * np.array(surf[10:12], "f4")
                value = sample(albedo, st)*tint if albedo is not None else tint
                if mask is not None:
                    factor = sample(mask, st)
                    if int(surf[8]) & 2:
                        value *= factor
                    if int(surf[8]) & 1 and np.any(factor < surf[9]):
                        raise ValueError("Cutouts require an alpha-tested visibility pass")
                base[y, x] = value * opacity + base[y, x] * (1-opacity)
                output[y, x] = swatch(name)

    draw()
    shade()
    projectors = doc.get("projectors", {})
    if projectors and not only:
        counts.update(project_decals(project, projectors, base, output, frame, eye, inv, focal))
    if any(data.get("transmission") for _, data, _ in surfaces):
        ids.fill(-1)
        draw(True)
        shade()
    return Image.fromarray(output), Image.fromarray(srgb(base)), counts


def project_decals(project, projectors, base, output, frame, eye, inv, focal):
    """Project onto the visible surface using the same volume and edge fade as the player."""
    h, w = inv.shape
    y, x = np.nonzero(inv)
    normalized = np.column_stack((x+.5-w/2, h/2-y-.5, np.full(len(x), focal)))
    world = (normalized @ frame / (focal*inv[y, x, None]) + eye).astype("f4")
    counts = {}

    @lru_cache(maxsize=3)
    def layer(index):
        data = rgba(local(project, "decals", projectors["images"][index]))
        return np.dstack((linear(data[..., :3]), data[..., 3].astype("f4")/255))

    for entry in sorted(projectors["entries"], key=lambda p: p["order"]):
        row = entry["record"]
        transform = np.asarray(row[:12], "f4").reshape(3, 4)
        q = world @ transform[:, :3].T + transform[:, 3]
        select = np.flatnonzero((abs(q) <= 1).all(axis=1))
        if not len(select):
            continue
        name = "decal/" + entry["material"].split("/")[-1]
        for offset in range(0, len(select), 65536):
            i = select[offset:offset+65536]
            st = .5 + q[i, 1:] * np.array([.5, -.5], "f4")
            color = sample(layer(row[15]), st, repeat=False)
            ink = color[:, :3] / np.maximum(color[:, 3:], 1/255) if row[21] else color[:, :3]
            alpha = color[:, 3:]
            if row[20] > 0:
                alpha = alpha * np.clip((1-abs(q[i, :1]))*row[20], 0, 1)
            target = base[y[i], x[i]]
            base[y[i], x[i]] = target + alpha*(np.minimum(ink, 1)*row[12:15]-target)
            painted = i[alpha[:, 0] > 1/255]
            output[y[painted], x[painted]] = swatch(name)
            counts[name] = counts.get(name, 0) + len(painted)
    return counts


@lru_cache(maxsize=32)
def face(size, mono=False):
    return ImageFont.truetype("DejaVuSansMono.ttf" if mono else "DejaVuSans-Bold.ttf", size)


def caption(draw, pos, number, name, extra):
    x, y = pos
    width = max(270, round(draw.textlength(extra, font=face(15, True))) + 35)
    draw.rounded_rectangle((x, y, x+width, y+65), 7, fill=SURFACE)
    draw.rectangle((x+1, y+8, x+5, y+58), fill=ACCENT)
    draw.text((x+16, y+8), number, font=face(21), fill=ACCENT)
    draw.text((x+61, y+8), name, font=face(21), fill=TEXT)
    draw.text((x+16, y+37), extra, font=face(15, True), fill=MUTED)


def save(image, dest):
    image.save(dest, format="WEBP", quality=96, method=5)
    return dict(name=dest.name, sha256=sha256(dest.read_bytes()).hexdigest())


def gallery(project, raster, dest, public=False):
    """Fixed 16:9 grids. The source fishing boat is never included in the public views."""
    doc = read(project / "schwartz.json")
    only = None
    if public:
        only = doc["unreal"]["oceanActors"]["hull"]
        hull, = [a for a in doc["actors"] if a["name"] == only]
        if hull["asset"] != "Sable":
            raise ValueError("This sheet only accepts the original public Sable replacement")
        def shot(position):
            basis = transform(hull)
            return dict(position=hull["at"]+basis@position, target=hull["at"]+basis@[0, 3.65, 0], fov=36)
        scenes = [("Sable  /  Fore", shot([13, 9, 16])), ("Sable  /  Aft", shot([-17, 8, -15]))]
    else:
        cameras = {c["name"]: c["camera"] for c in doc["unreal"]["cameras"]}
        scenes = [("Street", cameras["CineCameraActor_1"]), ("Bridge", cameras["CineCameraActor_0"])]
    image = Image.new("RGB", (1920, 1080), SURFACE)
    draw = ImageDraw.Draw(image)
    report = {}
    for i, (name, camera) in enumerate(scenes):
        ids, base, counts = views(project, camera, raster, only=only)
        y = 540*i
        image.paste(ids, (0, y))
        image.paste(base, (960, y))
        caption(draw, (22, y+19), f"{i+1:02d}", name, "MATERIAL ID")
        caption(draw, (982, y+19), f"{i+1:02d}", name, "UNLIT BASE COLOUR")
        report[name] = dict(sorted(counts.items()))
    draw.rectangle((0, 538, 1919, 541), fill=SURFACE)
    draw.rectangle((958, 0, 961, 1079), fill=SURFACE)
    return dict(**save(image, dest), visibleSamples=report)


def thumbnail(value):
    """Show an unshaded texture sample over a checker for transparent decals."""
    ink, opacity = value
    h, w = ink.shape[:2]
    y, x = np.indices((h, w))
    check = np.where((y//12 + x//12) % 2, .055, .025)[..., None]
    samples = ink * opacity + check*(1-opacity)
    return Image.fromarray(srgb(samples)).resize((91, 91), Image.Resampling.LANCZOS)


def palette(project):
    doc = read(project / "schwartz.json")
    pictures, notes = {}, {}
    for key in sorted({item["asset"] for item in doc["actors"]} & set(doc["assets"])):
        folder = local(project, "assets", key)
        data = read(folder / "asset.json")
        for i, name in enumerate(data["material_names"]):
            if name in pictures:
                continue
            row = data["materials"][i]
            paper = np.array(row[:3], "f4")
            ink = np.broadcast_to(paper, (128, 128, 3))
            note = "CONSTANT"
            if row[3] >= 0:
                layer = data["layers"][row[3]]
                ink = linear(rgba(local(folder, layer["a"]))[..., :3]) * paper
                note = "TEXTURED"
                if row[8] & 2:
                    ink *= rgba(local(folder, layer["c"]))[..., 3:4]/255
                    note = "PAINT MASK"
            if row[7] > 0:
                note = "EMITTER"
            if row[8] & 8:
                note = "1 Hz EMITTER"
            pane = data.get("transmission", {}).get(str(i))
            if pane:
                note = f"GLASS  /  {pane['opacity']:.0%}"
            notes[name] = note
            pictures[name] = thumbnail((ink, pane["opacity"] if pane else 1))
    pack = doc.get("projectors", {})
    for entry in pack.get("entries", []):
        name = "decal/" + entry["material"].split("/")[-1]
        if name in pictures:
            continue
        row = entry["record"]
        data = rgba(local(project, "decals", pack["images"][row[15]]))
        opacity = data[..., 3:4]/255
        ink = np.minimum(linear(data[..., :3])/np.maximum(opacity, 1/255), 1)
        pictures[name] = thumbnail((ink*row[12:15], opacity))
        notes[name] = "DECAL"
    return pictures, notes


def ledger(project, names, dest):
    images, notes = palette(project)
    result = Image.new("RGB", (1920, 1080), SURFACE)
    draw = ImageDraw.Draw(result)
    draw.text((34, 24), "Lower Sector", font=face(34), fill=TEXT)
    draw.text((312, 34), "MATERIAL LIBRARY   /   ID COLOUR  +  UNLIT INPUT", font=face(19, True), fill=ACCENT)
    draw.text((1880, 32), f"{len(images)} / {len(names)} ASSIGNED", anchor="ra", font=face(21, True), fill=MUTED)
    for i, name in enumerate(names):
        x, y = 33+(i%6)*310, 92+(i//6)*107
        draw.rounded_rectangle((x, y, x+300, y+98), 6, fill=(28, 37, 49))
        label = name.split("/")[-1]
        font = face(17)
        if draw.textlength(label, font=font) > 189:
            label = label.replace("_", " ")
        while draw.textlength(label, font=font) > 189 and font.size > 10:
            font = face(font.size-1)
        draw.text((x+104, y+15), label, font=font, fill=TEXT)
        if name in images:
            result.paste(images[name], (x+4, y+4))
            color = swatch(name)
            draw.rectangle((x+105, y+47, x+132, y+65), fill=color)
            draw.text((x+140, y+46), "#%02X%02X%02X" % color, font=face(15, True), fill=MUTED)
            draw.text((x+104, y+72), notes[name], font=face(13, True), fill=ACCENT)
        else:
            draw.rectangle((x+5, y+5, x+94, y+94), fill=SURFACE)
            draw.line((x+24, y+69, x+74, y+24), width=2, fill=MUTED)
            draw.text((x+104, y+66), "UNASSIGNED", font=face(15, True), fill=(251, 146, 104))
    return save(result, dest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", required=True, type=Path)
    parser.add_argument("--after", required=True, type=Path)
    parser.add_argument("--sable", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    names = sorted(palette(args.after)[0], key=lambda name: (name.startswith("decal/"), name))
    if len(names) != 51:
        raise ValueError("Expected 36 Lower Sector surface identities and 15 projector identities")
    output = dict(schema=1, scope="CPU unlit diagnostics. Both views use the original camera poses. "
                  "ID samples include a decal where coverage exceeds 1/255. Counts include overwritten samples.")
    with tempfile.TemporaryDirectory() as work:
        raster = rasterizer(Path(work))
        for label, root in (("before", args.before), ("after", args.after)):
            output[label] = gallery(root, raster, args.out/f"quality-02-materials-{label}.webp")
            output["palette-"+label] = ledger(root, names, args.out/f"quality-02-palette-{label}.webp")
        if args.sable:
            output["sable"] = gallery(args.sable, raster, args.out/"quality-02-materials-sable.webp", True)
    print(json.dumps(output, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
