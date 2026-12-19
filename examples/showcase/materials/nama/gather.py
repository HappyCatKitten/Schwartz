"""Resolve and download only the maps referenced by the showcase."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
from discover import ROOT
from fetch_asset import fetch

RAW = ROOT / 'raw'


def run():
    snapshot = ROOT / 'sources.json'
    manifest = json.loads(snapshot.read_text())
    jobs = [v for layer in manifest.values() for v in layer.values()]

    def download(entry):
        path = RAW / Path(entry['url']).name
        fetch(entry, path)
        return f"OK {path.name}"

    with ThreadPoolExecutor(max_workers=2) as pool:
        for i, result in enumerate(pool.map(download, jobs)):
            print(i + 1, len(jobs), result, flush=True)


if __name__ == '__main__':
    run()
