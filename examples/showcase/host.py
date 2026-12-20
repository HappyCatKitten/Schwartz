#!/usr/bin/env python3
"""Bundle one Schwartz film for static HTTP hosting, with two quality tiers.

Use the same SOURCE, COOKED and PLAYER paths as pack.py, then a directory.
Serve that directory via HTTP. Compact is the default, ?quality=full loads
the detailed version. sizes.json counts binary payload bytes for each mode.
"""
import argparse
import base64
import gzip
from hashlib import sha256
import html
import json
from pathlib import Path
import re
import tempfile

from pack import HERE, inline, reflection_files


CHUNK_BYTES = 8 * 1024**2
PROFILES = ('compact', 'full')

# The SDK and player still use their usual decodePayload and decodeBytes APIs.
# Network assets are already Uint8Arrays. The SDK's gzip streams stay compressed
# until the engine actually needs them.
LOADER = r"""
async function loadHostedStage(node) {
    const {meta, pack, network} = JSON.parse(node.textContent);
    const compact = new URLSearchParams(location.search).get("quality") !== "full";
    const version = network[compact ? "compact" : "full"];
    const jobs = [...network.shared, ...version.chunks];
    const geometry = network.geometry;
    if (geometry) {
        const mode = new URLSearchParams(location.search).get("geometry");
        geometry.mode = ["stream", "pages", "roots"].includes(mode) ? mode : "resident";
        if (geometry.mode !== "resident") {
            meta.detail = meta.detail.filter(row => !row.residentOnly);
        } else if (!compact) jobs.push(...geometry.resident);
    }
    const lighting = new URLSearchParams(location.search).get("light")==="day" ? "day" : "night";
    const capture = network.reflections?.[lighting];
    if (capture) jobs.push(...capture.chunks);
    const total = jobs.reduce((n, job) => n + job[1], 0);
    const progress = document.getElementById("progress");
    const state = document.getElementById("state");
    const buffers = [];
    const controller = new AbortController();
    const {signal} = controller;
    let loaded = 0, pending = 0, index = 0, closing = false;
    let timer, stalled = false;
    function resetDeadline() {
        clearTimeout(timer);
        timer = setTimeout(() => {
            stalled = true;
            controller.abort();
        }, 60000);
    }
    function update() {
        pending = 0;
        const ratio = loaded / total;
        progress.value = .80 * ratio;
        const mb = bytes => (bytes / 1e6).toFixed(1);
        state.textContent = "Downloading " + Math.floor(ratio * 100) + "% · " +
            mb(loaded) + " / " + mb(total) + " MB";
        galleryMessage("progress", {loaded, total});
    }
    function cancel() {
        closing = true;
        controller.abort();
    }
    function receive(event) {
        if (event.source === parent && event.origin === location.origin &&
            event.data?.type === "schwartz:dispose") cancel();
    }
    function pageHide(event) {
        if (!event.persisted) cancel();
    }
    async function download([hash, size, spans]) {
        const response = await fetch("./chunks/" + hash + ".bin", {
            mode: "same-origin", signal
        });
        if (!response.ok || !response.body) {
            throw new Error("Scene download failed (HTTP " + response.status + "). Reload to retry.");
        }
        const data = new Uint8Array(size);
        const reader = response.body.getReader();
        let cursor = 0;
        while (true) {
            const {done, value} = await reader.read();
            if (done) break;
            if (signal.aborted) throw new DOMException("Film closed", "AbortError");
            resetDeadline();
            if (cursor + value.length > size) throw new Error("Unexpected scene data. Reload to retry.");
            data.set(value, cursor);
            cursor += value.length;
            loaded += value.length;
            if (!pending) pending = requestAnimationFrame(update);
        }
        if (cursor !== size) throw new Error("Scene download was incomplete. Reload to retry.");
        if (globalThis.crypto?.subtle) {
            const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
            const token = Array.from(digest, b => b.toString(16).padStart(2, "0")).join("");
            if (token !== hash) throw new Error("Scene data is corrupt. Reload to retry.");
        }
        // A resource can span several out-of-order chunks. Each span owns
        // a disjoint range, and repeated textures reuse the same buffer.
        cursor = 0;
        for (const [id, offset, length] of spans) {
            const buffer = buffers[id] ??= new Uint8Array(network.lengths[id]);
            buffer.set(data.subarray(cursor, cursor + length), offset);
            cursor += length;
        }
    }
    async function worker() {
        while (!signal.aborted && index < jobs.length) await download(jobs[index++]);
    }
    addEventListener("message", receive);
    addEventListener("pagehide", pageHide);
    try {
        update();
        resetDeadline();
        await Promise.all(Array.from({length: Math.min(4, jobs.length)}, worker));
        if (signal.aborted) throw new DOMException("Film closed", "AbortError");
        if (pending) cancelAnimationFrame(pending);
        update();
        const resolve = entries => Object.fromEntries(
            Object.entries(entries).map(([key, id]) => [key, buffers[id]])
        );
        payload.wasm = buffers[network.sdk.wasm];
        payload.project.data = buffers[network.sdk.project];
        payload.textures = resolve(network.sdk.textures);
        const blobs = resolve(version.files);
        if (capture) blobs[lighting + ".scre"] = buffers[capture.id];
        return {meta, pack, compact, blobs, geometry};
    } catch (error) {
        controller.abort();
        if (closing) throw new DOMException("Film closed", "AbortError");
        if (stalled) throw new Error("Scene download timed out. Reload to retry.");
        if (error instanceof TypeError || error?.name === "AbortError") {
            throw new Error("Scene download was interrupted. Check the connection and reload.");
        }
        throw error;
    } finally {
        clearTimeout(timer);
        if (pending) cancelAnimationFrame(pending);
        removeEventListener("message", receive);
        removeEventListener("pagehide", pageHide);
    }
}
"""


def write(path, data):
    """Publish complete files. A concurrent reader never sees a partial chunk."""
    if not path.is_symlink() and path.is_file() and path.read_bytes() == data:
        return
    handle = tempfile.NamedTemporaryFile(dir=path.parent, delete=False)
    temp = Path(handle.name)
    try:
        with handle:
            handle.write(data)
        temp.chmod(0o644)
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


class Pool:
    """Assign one identifier to each distinct binary payload in either tier."""

    def __init__(self):
        self.items = []
        self.ids = {}

    def add(self, data):
        if not data:
            raise ValueError("Empty stage asset")
        digest = sha256(data).digest()
        if digest not in self.ids:
            self.ids[digest] = len(self.items)
            self.items.append(data)
        return self.ids[digest]

    def chunks(self, selected, folder):
        # Balance each group to avoid a tail of tiny requests. Content common
        # to both editions lives in its own group and is downloaded just once.
        total = sum(len(self.items[i]) for i in selected)
        if not total:
            return []
        count = (total + CHUNK_BYTES - 1) // CHUNK_BYTES
        width = (total + count - 1) // count
        chunk = bytearray()
        spans = []
        jobs = []

        def flush():
            digest = sha256(chunk).hexdigest()
            write(folder / (digest + '.bin'), chunk)
            jobs.append([digest, len(chunk), spans.copy()])
            chunk.clear()
            spans.clear()

        for file_id in sorted(selected):
            view = memoryview(self.items[file_id])
            cursor = 0
            while cursor < len(view):
                size = min(width - len(chunk), len(view) - cursor)
                spans.append([file_id, cursor, size])
                chunk.extend(view[cursor:cursor + size])
                cursor += size
                if len(chunk) == width:
                    flush()
        if chunk:
            flush()
        return jobs


def unpack_sdk(path, pool):
    """Extract the generated SDK data literal without evaluating its JS."""
    code = path.read_text(encoding="utf-8")
    marker = re.search(r"(?m)^const payload\s*=\s*", code)
    if not marker:
        raise ValueError("The cooked SDK must contain a project payload")
    payload, end = json.JSONDecoder().raw_decode(code, marker.end())

    def unpack(value):
        return pool.add(base64.b64decode(value, validate=True))

    sdk = dict(wasm=unpack(payload.pop("wasm")),
               project=unpack(payload["project"].pop("data")),
               textures={name: unpack(value)
                         for name, value in payload.pop("textures").items()})
    code = code[:marker.end()] + inline(payload) + code[end:]
    if re.search(r"[A-Za-z0-9+/]{4096,}", code):
        raise ValueError("Unrecognized binary payload in sdk.mjs")
    code, count = re.subn(r"(function decodeBytes\(encoded\)\s*\{)",
                          r"\1\n    if (encoded instanceof Uint8Array) return encoded;",
                          code, count=1)
    if count != 1:
        raise ValueError("Cannot locate decodeBytes in sdk.mjs")
    return code, sdk


def asset(root, key, compact=False):
    path = (root / key).resolve()
    if not path.is_relative_to(root):
        raise ValueError(f"Outside the project directory: {key}")
    if compact:
        alternate = path.parent / "compact" / path.name
        if alternate.is_file():
            path = alternate.resolve()
            if not path.is_relative_to(root):
                raise ValueError(f"Outside the project directory: {key}")
    return path


def package(source, cooked, player, destination, geometry=False):
    """Create index.html, sizes.json and content-addressed binary chunks."""
    source = source.resolve()
    cooked = cooked.resolve()
    destination = destination.resolve()
    folder = destination / "chunks"
    if folder.is_symlink():
        raise ValueError("The chunks folder must be local to the destination")
    folder.mkdir(exist_ok=True, parents=True)
    meta = json.loads((cooked / "meta.json").read_text(encoding="utf-8"))
    pack = json.loads((cooked / "pack.json").read_text(encoding="utf-8"))
    entry = [HERE / "score.js", player, HERE / "player.js"]
    if destination / "index.html" in {p.resolve() for p in entry}:
        raise ValueError("Choose an output path distinct from the sources")
    pool = Pool()
    module, sdk = unpack_sdk(cooked / "sdk.mjs", pool)
    if geometry:
        from geometry import split, pages
        if "mountDetailGeometry(" not in module:
            raise ValueError("Rebuild the Cove SDK with --geometry first")
        archives = split(cooked, meta)
        entry.insert(-1, HERE / "mesh_pages.js")
    resources = [layer[key] for key in "abc" for layer in pack["layers"]]
    resources += pack["images"] + pack["lightmaps"] + pack.get("auxiliary", [])
    path_ids = {}
    files = {quality: {} for quality in PROFILES}
    for key in dict.fromkeys(resources):
        for quality in PROFILES:
            path = asset(source, key, quality == "compact")
            if path not in path_ids:
                path_ids[path] = pool.add(path.read_bytes())
            files[quality][key] = path_ids[path]

    def stream(key, both=True):
        data = asset(cooked, key).read_bytes()
        number = pool.add(gzip.compress(data, compresslevel=7, mtime=0))
        files["full"][key] = number
        if both:
            files["compact"][key] = number

    for key in meta.get("streams", []):
        stream(key)
    for row in meta.get("detail", []):
        stream(row["file"], row["tier"] == 1)

    shared = set(files["compact"].values()) & set(files["full"].values())
    shared.update([sdk["wasm"], sdk["project"], *sdk["textures"].values()])
    # A renderer update should cost a Wasm download, even for scenes with
    # hundreds of MB of shared geometry, lightmaps and materials.
    runtime = {sdk["wasm"]}
    if "radiance" in meta:
        runtime.add(files["full"][meta["radiance"]["file"]])
    cards = {files["full"][meta["surfaceCache"]["file"]]} if "surfaceCache" in meta else set()
    if cards and "setSurfaceCache(" not in module:
        raise ValueError("Rebuild the Lower Sector SDK with surface_cache")
    jobs = (pool.chunks(runtime, folder) + pool.chunks(cards, folder)
            + pool.chunks(shared - runtime - cards, folder))
    network = dict(sdk=sdk, lengths=list(map(len, pool.items)), shared=jobs)
    active = {name for name, _, _ in jobs}
    largest_capture = 0
    for light, data in reflection_files(cooked, meta).items():
        number = pool.add(data)
        chunks = pool.chunks({number}, folder)
        network.setdefault("reflections", {})[light] = dict(id=number, chunks=chunks)
        active.update(name for name, _, _ in chunks)
        largest_capture = max(largest_capture, len(data))
    network["lengths"] = list(map(len, pool.items))
    resident = set()
    extra = 0
    if geometry:
        # Isolate just the conventional high-detail runs. Both routes reuse
        # every other chunk, including all the non-streamed near geometry.
        resident = {files["full"][r["file"]] for r in meta["detail"] if r.get("residentOnly")}
        resident -= shared | {files["full"][r["file"]] for r in meta["detail"] if not r.get("residentOnly")}
        classic = pool.chunks(resident, folder)
        active.update(name for name, _, _ in classic)
        models = []
        for slot, path in archives.items():
            parts = []
            for block in pages(path):
                compressed = gzip.compress(block, compresslevel=7, mtime=0)
                name = sha256(compressed).hexdigest()
                write(folder / (name + ".bin"), compressed)
                parts.append([name, len(compressed), len(block)])
                if name not in active:
                    extra += len(compressed)
                active.add(name)
            models.append(dict(slot=slot, parts=parts))
        network["geometry"] = dict(resident=classic, models=models)
        print(f"Virtual geometry · {len(models)} scans, {extra:,} B in optional pages")
    sizes = {}
    for quality in PROFILES:
        chunks = pool.chunks(set(files[quality].values()) - shared - resident, folder)
        network[quality] = dict(files=files[quality], chunks=chunks)
        sizes[quality] = largest_capture + sum(size for _, size, _ in jobs + chunks)
        if geometry and quality == "full":
            sizes[quality] += sum(size for _, size, _ in classic)
        active.update(name for name, _, _ in chunks)

    sources = [p.read_text(encoding="utf-8") for p in entry]
    if "loadHostedStage" not in sources[-1]:
        raise ValueError("The shared film player is missing the hosted loader hook")
    module = "\n".join([module, LOADER, *sources])
    module = re.sub("</script", lambda _: "<\\/script", module, flags=re.I)
    stage = inline(dict(meta=meta, pack=pack, network=network))
    page = (HERE / "film.html").read_text(encoding="utf-8")
    page = page.replace("%TITLE%", html.escape(meta["title"]))
    page = page.replace("%CREDIT%", html.escape(meta["source"]))
    page = page.replace("%STAGE%", stage).replace("%CODE%", module)
    data = page.encode("utf-8")
    if len(data) > 32 * 1024**2:
        raise ValueError("Oversized scene index")
    write(destination / "sizes.json", (inline(sizes) + "\n").encode())
    write(destination / "index.html", data)
    # This directory belongs to this one scene. Preserve any unrelated files.
    for path in folder.glob("*.bin"):
        if re.fullmatch(r"[a-f0-9]{64}", path.stem) and path.stem not in active:
            path.unlink()
    print(f"{meta['title']} · {len(data):,} B index, {len(active)} chunks, "
          f"{sizes['compact']:,} B compact, {sizes['full']:,} B full")
    return sizes


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("cooked", type=Path)
    cli.add_argument("player", type=Path)
    cli.add_argument("output", type=Path, help="Dedicated hosted scene directory")
    cli.add_argument("--geometry", action="store_true", help="Offer optional streamed Cove scans")
    args = cli.parse_args()
    package(args.source, args.cooked, args.player, args.output, args.geometry)
