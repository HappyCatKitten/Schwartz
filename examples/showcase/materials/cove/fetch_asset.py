"""Small, throttled client for requested Poly Haven downloadable assets."""
from hashlib import md5
import subprocess
import threading
import time
from pathlib import Path
from discover import AGENT

_LIMIT = threading.Lock()
_LAST = [0.0]


def verify(data: bytes, entry: dict) -> bool:
    return len(data) == entry['size'] and md5(data, usedforsecurity=False).hexdigest() == entry['md5']


def fetch(entry: dict, cache: Path | None = None) -> bytes:
    url = entry['url']
    if not url.startswith('https://dl.polyhaven.org/file/ph-assets/'):
        raise ValueError(url)
    if cache and cache.is_file():
        data = cache.read_bytes()
        if verify(data, entry):
            return data
        raise ValueError(f'Corrupt download {cache}')
    with _LIMIT:
        delay = 0.40 - (time.monotonic() - _LAST[0])
        if delay > 0:
            time.sleep(delay)
        _LAST[0] = time.monotonic()
    command = ['curl','--fail','--silent','--show-error','--location','--max-time','90',
               '--retry','2','--retry-delay','3','--max-filesize',str(entry['size']),'-A',AGENT,url]
    output = subprocess.run(command,stdout=subprocess.PIPE,check=True)
    data = output.stdout
    if not verify(data, entry):
        raise ValueError(f'Invalid bytes from {url}')
    if cache:
        cache.parent.mkdir(parents=True,exist_ok=True)
        cache.write_bytes(data)
    return data
