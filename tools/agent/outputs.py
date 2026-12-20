"""Replace only generated directories and preserve unexpected files."""

from .project import inside, read, write

GENERATOR = "schwartz-agent/1"


def check_destination(dest, marker):
    """A generic report.json is not permission to delete its neighbours."""
    if not dest.exists():
        return
    refusal = f"Refusing to overwrite an unrelated directory: {dest}"
    if not dest.is_dir() or dest.is_symlink():
        raise ValueError(refusal)
    entries = list(dest.iterdir())
    if not entries:
        return
    path = inside(dest, marker)
    if not path.is_file():
        raise ValueError(refusal)
    info = read(path)
    if (
        not isinstance(info, dict)
        or info.get("generator") != GENERATOR
        or not isinstance(info.get("generated_files"), list)
    ):
        raise ValueError(refusal)
    owned = set(info["generated_files"])
    for entry in entries:
        if entry.is_symlink() or not entry.is_file() or entry.name not in owned:
            raise ValueError(f"Refusing to delete an unexpected file or directory: {entry}")


def install(folder, dest, marker):
    # Record the full set, including the gallery and any comparison files.
    report = read(folder / marker)
    report.update(generator=GENERATOR, generated_files=sorted(p.name for p in folder.iterdir()))
    write(folder / marker, report)
    check_destination(dest, marker)
    previous = folder.parent / ("old-" + folder.name)
    if dest.exists():
        dest.rename(previous)
    try:
        dest.parent.mkdir(parents=True, exist_ok=True)
        folder.rename(dest)
    except Exception:
        if previous.exists():
            previous.rename(dest)
        raise
