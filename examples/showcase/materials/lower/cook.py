#!/usr/bin/env python3
"""Offline WebGL 2 texture cooker for Michael Altuna's Lower Sector (CC0).

Inputs are the artist's original TGA/PNG sources, without extraction or any
Unreal Engine dependency. Generate WebP array layers and an index for Schwartz.
Requires Python 3.10+, Pillow with WebP, NumPy and opencv-python-headless.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import io
import json
from pathlib import Path
import zipfile

import cv2
import numpy as np
from PIL import Image, features

from material_parameters import EMISSION, PAINT, SPECIAL, DECAL_NAMES, DECALS

HERE = Path(__file__).resolve().parent
SOURCE_SHA256 = "09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb"
# Keep layer IDs stable even if the package is re-ordered.
LAYERS = (
    ("ground_Street01", "ground_Street01_BaseColor_Mat"),
    ("Apartments01", "M_Apartment01"),
    ("BG_buildings", "M_BG_Building01"),
    ("Bot", "M_Bottington"),
    ("B_01_corner01", "M_B01_Corner01"),
    ("B_01_mid01", "M_B01_Mid01"),
    ("BuildingPaneling01", "M_BuildingPaneling01"),
    ("CableTower01", "M_CablePower"),
    ("ConcreteWalls01", "M_ConcreteWalls01"),
    ("Entrance01", "M_Entrance01"),
    ("Entrance01top", "M_EntranceTop01"),
    ("Entrance02", "M_Entrance02"),
    ("Lightpole01", "M_Lightpole01"),
    ("Pipes", "M_Pipes1"),
    ("PowerBox", "M_PowerBox"),
    ("PowerCar", "M_PowerCar"),
    ("RollDoor", "M_RollDoor01"),
    ("RoofTop", "M_RoofTop"),
    ("Sidewalk", "M_SideWalk"),
    ("Skybridge", "M_Skybridge"),
    ("SkyTower", "M_SkyTower"),
    ("Tower8x", "M_Tower8x"),
    ("Wall01", "M_Wall01"),
    ("Wall6x_01", "M_Wall6x"),
    ("Workshop", "M_Workshop"),
)
MASKS = {"Tower8x": "_PanelMask.png", "Wall6x_01": "_Mask.png"}

# Use the sRGB transfer curve only for author colors, never for scalar maps.
_CODES = np.arange(256, dtype=np.float64) / 255.0
_LINEAR = np.where(_CODES <= 0.04045, _CODES / 12.92, ((_CODES + 0.055) / 1.055) ** 2.4)
_TO_LINEAR = _LINEAR.astype(np.float32)
_T = np.arange(65536, dtype=np.float64) / 65535.0
_TO_SRGB = np.rint(255.0 * np.where(_T <= 0.0031308, 12.92 * _T,
                                   1.055 * _T ** (1 / 2.4) - 0.055)).astype(np.uint8)


def sha(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def make_index(paths: set[str], size: int) -> tuple[dict, list[str]]:
    suffix = "_BaseColor.tga"
    roots = {Path(p).name.removesuffix(suffix): p.removesuffix(suffix)
             for p in paths if p.endswith(suffix)}
    if roots.keys() != {name for name, _ in LAYERS}:
        raise ValueError("Unexpected set of source materials")
    material_ids = {}
    layers = []
    for layer, (name, material) in enumerate(LAYERS):
        root = roots[name]
        for ending in (suffix, "_Normal.tga", "_OcclusionRoughnessMetallic.tga"):
            if root + ending not in paths:
                raise ValueError(f"Missing {root + ending}")
        if name in MASKS and root + MASKS[name] not in paths:
            raise ValueError(f"Missing tint mask for {name}")
        layers.append({
            "index": layer, "name": name, "material": material,
            "a": f"a{layer}.webp", "b": f"b{layer}.webp", "c": f"c{layer}.webp",
            "hasEmission": root + "_Emissive.tga" in paths, "hasMask": name in MASKS,
            "emissionGain": EMISSION.get(material, 0.0), "uvScale": [1.0, 1.0],
        })
        material_ids[material] = layer
    for template, count in (("Tower8x", 4), ("Wall6x", 3)):
        for n in range(count):
            material_ids[f"MI_{template}_Inst{n or ''}"] = material_ids[f"M_{template}"]
    return {
        "version": 1,
        "source": "Lower Sector, Michael Altuna (CC0)",
        "sourceSha256": SOURCE_SHA256,
        "origin": "top-left",
        "alphaMin": 1,
        "sizes": {"a": size, "b": size, "c": size // 2},
        "channels": {
            "a": ["baseR_srgb", "baseG_srgb", "baseB_srgb", "occlusion"],
            "b": ["normalX_dx", "normalY_dx", "roughness", "metallic"],
            "c": ["emissionR_srgb", "emissionG_srgb", "emissionB_srgb", "tintMask"],
        },
        "layers": layers, "materials": material_ids,
        "instances": {m: {"layer": material_ids[m], "paintColor": PAINT.get(m, [1, 1, 1])}
                      for m in material_ids if m.startswith("MI_")},
        "special": SPECIAL,
    }, [roots[name] for name, _ in LAYERS]


def read_image(archive: zipfile.ZipFile, entry: str, mode: str = "RGB") -> np.ndarray:
    # Pillow interprets the TGA origin flag and presents top-left pixels.
    with Image.open(io.BytesIO(archive.read(entry))) as image:
        if image.mode != mode or image.width != image.height or image.width not in (1024, 2048):
            raise ValueError(f"Unexpected image mode or size {entry}: {image.mode} {image.size}")
        return np.asarray(image)


def area(src: np.ndarray, size: int) -> np.ndarray:
    if src.shape[0] == src.shape[1] == size:
        return src
    if src.shape[0] % size or src.shape[1] % size:
        raise ValueError("Expected integer downsampling ratio")
    return cv2.resize(src, (size, size), interpolation=cv2.INTER_AREA)


def reduce_color(src: np.ndarray, size: int) -> np.ndarray:
    if src.shape[0] == src.shape[1] == size:
        return src
    linear = area(cv2.LUT(src, _TO_LINEAR), size)
    return _TO_SRGB[np.rint(linear * 65535.0).astype(np.uint16)]


def reduce_normals(src: np.ndarray, size: int) -> np.ndarray:
    if src.shape[0] == src.shape[1] == size:
        return src[:, :, :2]
    # Average real vectors and normalize before dropping Z. Retain the UE
    # DirectX green channel. Its sign depends on the renderer's bitangent.
    v = area(src.astype(np.float32), size)
    v -= 127.5
    scale = 127.5 / np.maximum(np.sqrt(np.einsum("ijk,ijk->ij", v, v)), 1.0e-6)
    return np.clip(np.rint(v[:, :, :2] * scale[:, :, None] + 127.5), 0, 255).astype(np.uint8)


def webp(destination: Path, rgba: np.ndarray, color_quality: int, data_alpha: bool = True) -> int:
    # Nonzero data alpha keeps all color channels active through image decoders.
    if data_alpha:
        np.maximum(rgba[:, :, 3], 1, out=rgba[:, :, 3])
    stream = io.BytesIO()
    lossless = color_quality == 100
    Image.fromarray(rgba).save(stream, "WEBP", lossless=lossless, method=4,
                               quality=65 if lossless else color_quality, exact=True)
    data = stream.getvalue()
    with Image.open(io.BytesIO(data)) as decoded:
        check = np.asarray(decoded.convert("RGBA"))
        if not (np.array_equal(check, rgba) if lossless else np.array_equal(check[:, :, 3], rgba[:, :, 3])):
            raise ValueError(f"WebP round trip failed for {destination.name}")
    temp = destination.with_suffix(".webp.tmp")
    temp.write_bytes(data)
    temp.replace(destination)
    return len(data)


def cook_one(source: Path, dest: Path, layer: dict, root: str,
             size: int, color_quality: int) -> list[int]:
    with zipfile.ZipFile(source) as archive:
        def read(suffix: str, mode: str = "RGB") -> np.ndarray:
            return read_image(archive, root + suffix, mode)

        orm = area(read("_OcclusionRoughnessMetallic.tga"), size)
        ab = np.empty((size, size, 4), np.uint8)
        ab[:, :, :3] = reduce_color(read("_BaseColor.tga"), size)
        ab[:, :, 3] = orm[:, :, 0]
        a_bytes = webp(dest / layer["a"], ab, color_quality)

        ab[:, :, :2] = reduce_normals(read("_Normal.tga"), size)
        ab[:, :, 2:] = orm[:, :, 1:]
        b_bytes = webp(dest / layer["b"], ab, 100)

        small = size // 2
        c = np.zeros((small, small, 4), np.uint8)
        if layer["hasEmission"]:
            c[:, :, :3] = reduce_color(read("_Emissive.tga"), small)
        if layer["hasMask"]:
            # Both masks are sampled sRGB by the original UE material. Since
            # array C alpha is linear, apply the transfer once, before filtering.
            mask = _TO_LINEAR[read(MASKS[layer["name"]], "L")]
            c[:, :, 3] = np.rint(255.0 * area(mask, small)).astype(np.uint8)
        else:
            c[:, :, 3] = 255
        c_bytes = webp(dest / layer["c"], c, 100)
    return [a_bytes, b_bytes, c_bytes]


def decal_path(folder: Path, name: str) -> Path:
    png = folder / f"{name}.png"
    return png if png.is_file() else folder / f"{name}.tga"


def decal_layer(folder: Path, index: int) -> dict:
    name = DECAL_NAMES[index]
    with Image.open(decal_path(folder, name)) as source:
        return {"index": index, "name": name, "file": f"d{index}.webp",
                "sourceSize": list(source.size)}


def resize_decal(source: np.ndarray, size: int) -> np.ndarray:
    """Resample in linear light with coverage weighting, then unassociate RGB."""
    h, w = source.shape[:2]
    if h == size and w == size:
        return source
    alpha = source[:, :, 3:4].astype(np.float32) / 255.0
    source = np.concatenate((_TO_LINEAR[source[:, :, :3]] * alpha, alpha), axis=-1)
    if w != size:
        mode = cv2.INTER_AREA if w > size else cv2.INTER_LINEAR
        source = cv2.resize(source, (size, h), interpolation=mode)
    if h != size:
        mode = cv2.INTER_AREA if h > size else cv2.INTER_LINEAR
        source = cv2.resize(source, (size, size), interpolation=mode)
    alpha = source[:, :, 3:4]
    linear = np.clip(source[:, :, :3] / np.maximum(alpha, 1.0e-8), 0.0, 1.0)
    rgba = np.empty((size, size, 4), dtype=np.uint8)
    rgba[:, :, :3] = _TO_SRGB[np.rint(65535.0 * linear).astype(np.uint16)]
    rgba[:, :, 3:4] = np.rint(alpha * 255.0).astype(np.uint8)
    return rgba


def cook_decal(folder: Path, dest: Path, size: int, layer: dict) -> int:
    with Image.open(decal_path(folder, layer["name"])) as image:
        rgba = np.array(image.convert("RGBA"))
    if layer["name"] in ("CC0", "CC01"):
        # The source contains no alpha. A color sampler provides opacity.
        rgba[:, :, 3] = np.rint(255.0 * _TO_LINEAR[rgba[:, :, 0]]).astype(np.uint8)
    if layer["name"] == "Decal_Face03":
        # The graph deliberately takes just the G output for BaseColor.
        rgba[:, :, :3] = rgba[:, :, 1:2]
    rgba = resize_decal(rgba, size)
    return webp(dest / layer["file"], rgba, 100, data_alpha=False)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=HERE)
    parser.add_argument("--decals", type=Path, help="Directory containing original decal TGAs or their lossless PNG copies")
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--size", type=int, choices=[256, 512, 1024], default=1024)
    parser.add_argument("--color-quality", type=int, choices=range(1, 101), metavar="N", default=100,
                        help="Base color quality 1–99, or 100 for lossless. Packed data is always lossless.")
    parser.add_argument("--index-only", action="store_true", help="Only generate index.json")
    args = parser.parse_args()
    cv2.setNumThreads(1)
    if not features.check("webp"):
        parser.error("Pillow requires WebP support")
    if sha(args.source) != SOURCE_SHA256:
        parser.error("Unexpected source SHA-256. Verify the archive/version.")
    with zipfile.ZipFile(args.source) as archive:
        index, roots = make_index(set(archive.namelist()), args.size)
    if args.decals:
        index["decalLayers"] = [decal_layer(args.decals, i) for i in range(len(DECAL_NAMES))]
        index["decals"] = DECALS
        index["sizes"]["d"] = args.size
        index["channels"]["d"] = ["baseR_srgb", "baseG_srgb", "baseB_srgb", "opacity"]
    args.out.mkdir(parents=True, exist_ok=True)
    if not args.index_only:
        def encode(item):
            layer, root = item
            return cook_one(args.source, args.out, layer, root, args.size, args.color_quality)

        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            jobs = pool.map(encode, zip(index["layers"], roots))
            total = np.zeros(3, dtype=np.int64)
            for layer, sizes in zip(index["layers"], jobs):
                print(f"{layer['index']:2d} {layer['name']:<20} {sum(sizes):>9,} B", flush=True)
                total += sizes
            print(f"WebP bytes by array {total.tolist()}, total {sum(total):,} B")
            if args.decals:
                def decal(item):
                    return cook_decal(args.decals, args.out, args.size, item)

                amount = sum(pool.map(decal, index["decalLayers"]))
                print(f"Decal array {amount:,} B")
    (args.out / "index.json").write_text(json.dumps(index, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
