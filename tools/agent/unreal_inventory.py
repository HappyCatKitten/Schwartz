"""Source-package and plugin coverage for the CLI and the local agent bridge.

A descriptor on disk is evidence of installation, never a successful module load.
"""
from collections import Counter
import math
import os
from pathlib import Path


EXTENSIONS = {".umap", ".uasset", ".uexp", ".ubulk", ".uptnl"}


def parse_region(value):
    """Use a single string in argparse and in the agent schema, including negative values."""
    try:
        box = [float(s) for s in value.split(",")]
    except (AttributeError, TypeError, ValueError):
        box = []
    if (len(box) != 6 or not all(math.isfinite(x) for x in box)
            or any(a >= b for a, b in zip(box[:3], box[3:]))):
        raise ValueError("Use --region-cm=minX,minY,minZ,maxX,maxY,maxZ in UE centimetres. "
                         "All three intervals must be finite and increasing.")
    return box


class Packages:
    """Summarise the package tree in the existing map scan, without loading assets."""
    def __init__(self):
        self.files = Counter()
        self.bytes = self.unavailable = self.links = self.placeholders = 0
        self.external = Counter()
        self.actor_dirs = Counter()

    def scan_directory(self, folder, folders):
        self.links += sum((folder / f).is_symlink() for f in folders)

    def visit(self, directory, rel_dir, filename, ext):
        if ext not in EXTENSIONS:
            return
        path = directory / filename
        if path.is_symlink():
            self.links += 1
            return
        try:
            if not path.is_file():
                self.unavailable += 1
                return
            size = path.stat().st_size
            if 0 < size < 1024:
                with path.open("rb") as f:
                    if f.read(48).startswith(b"version https://git-lfs.github.com/spec/"):
                        self.placeholders += 1
                        return
        except OSError:
            self.unavailable += 1
            return
        self.files[ext] += 1
        self.bytes += size
        if ext == ".uasset" and rel_dir.parts:
            kind = rel_dir.parts[0]
            if kind in ("__ExternalActors__", "__ExternalObjects__"):
                self.external[kind] += 1
            if kind == "__ExternalActors__":
                # Associate with an enumerated map directory. Package names and
                # the depth of the hash buckets vary between editor releases.
                self.actor_dirs[rel_dir.parts[1:]] += 1

    def summary(self, warnings, maps):
        for count, what in ((self.unavailable, "unreadable packages"),
                            (self.links, "linked packages or directories"),
                            (self.placeholders, "unresolved Git LFS pointers")):
            if count:
                warnings.append(f"Content scan excluded {count} {what}. Restore assets before export.")
        roots = {tuple(p.split("/")[2:]): p for p in maps}
        per_map = Counter()
        for folder, count in self.actor_dirs.items():
            while folder and folder not in roots:
                folder = folder[:-1]
            if folder:
                per_map[roots[folder]] += count
        return dict(files=dict(sorted(self.files.items())), bytes=self.bytes, linked=self.links,
                    unreadable=self.unavailable, lfs_pointers=self.placeholders,
                    external_actors_by_map=dict(sorted(per_map.items())),
                    external_actors=self.external["__ExternalActors__"],
                    external_objects=self.external["__ExternalObjects__"])


def plugin_descriptors(root, editor, requested):
    """Look in the two conventional locations. Don't follow links or plugin-specified paths."""
    locations = {"project": root / "Plugins"}
    if editor:
        path = Path(editor).absolute()
        if path.parent.parent.name.lower() == "binaries":
            locations["engine"] = path.parent.parent.parent / "Plugins"
    names = {p.casefold(): p for p in requested}
    found = {key: set() for key in locations}
    unavailable = set()
    for location, folder in locations.items():
        if not folder.is_dir() or folder.is_symlink():
            if location == "engine" or folder.is_symlink():
                unavailable.add(location)
            continue
        def unreadable(error):
            unavailable.add(location)

        for base, folders, files in os.walk(folder, onerror=unreadable):
            # Descend category directories only. UE does not search nested plugin roots.
            descriptors = [f for f in files if f.lower().endswith(".uplugin")]
            for filename in descriptors:
                label = names.get(filename[:-8].casefold())
                item = Path(base) / filename
                if label and not item.is_symlink() and item.is_file():
                    found[location].add(label)
            if descriptors:
                folders.clear()
            else:
                folders[:] = [f for f in folders if f not in {"Binaries", "Content", "Intermediate",
                              "Saved", "Source", ".git"} and not (Path(base) / f).is_symlink()]
    seen = set().union(*found.values())
    checked = "engine" in found and not unavailable
    return dict(project=sorted(found["project"]), engine=sorted(found.get("engine", [])),
                not_found=sorted(set(requested)-seen) if checked else [],
                unchecked=[] if checked else sorted(set(requested)-seen),
                scope="Plugin descriptors under Engine/Plugins and project Plugins. Loading is untested.")


def report(info, selected, staged, manifest):
    """Produce a relocatable conversion receipt. Keep source paths and temporary paths out."""
    warnings = info["warnings"]
    plugins = info["plugins"]
    omitted = sorted(set(plugins)-set(staged)) if staged is not None else []
    if omitted:
        warnings.append("Content staging omitted plugin declarations for " + ", ".join(omitted) +
                        ". Editor defaults can still enable built-in plugins.")
    if staged is not None and info["modules"]:
        warnings.append("Project modules excluded from staging: " + ", ".join(info["modules"]))
    partition = manifest["source"].get("partition", {})
    if not isinstance(partition, dict):
        raise ValueError("Invalid World Partition report")
    if partition.get("unobserved"):
        warnings.append(f"{partition['unobserved']} requested runtime actor descriptors are absent "
                        "from the loaded editor actor set. Inspect the partition report.")
    external = info["packages"]["external_actors_by_map"].get(selected, 0)
    if external and not partition.get("available"):
        warnings.append("External actors exist in this project. The editor did not return "
                        "a partition inventory for this map. Cell coverage is unknown.")
    return dict(version=1, map=selected, engine=info["engine"], content_only=staged is not None,
                packages=info["packages"], plugins=info["dependencies"]["descriptors"],
                enabled=plugins, staged=staged, omitted=omitted, modules=info["modules"],
                partition=partition, map_external_actors=external,
                behaviors="Project C++ and Blueprint graphs are not translated. "
                "Enabled adapters extract supported data only.")
