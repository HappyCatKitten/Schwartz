#!/usr/bin/env python3
"""Loopback development server for deployed Schwartz games and byte ranges."""
from functools import partial
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import argparse
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit


class GameHandler(SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map,
                      ".mjs": "text/javascript", ".wasm": "application/wasm",
                      ".scw": "application/octet-stream", ".scmesh": "application/octet-stream"}

    def send_head(self):
        self.remaining = 0
        base = Path(self.directory)
        try:
            path = base / unquote(urlsplit(self.path).path, errors="strict").lstrip("/")
            if path.is_dir():
                path = path / "index.html"
            path = path.resolve(strict=True)
            relative = path.relative_to(base)
            if any(part.startswith(".") for part in relative.parts) or not path.is_file():
                raise ValueError("Not a public asset")
            size = path.stat().st_size
            stream = path.open("rb")
        except (OSError, ValueError, RuntimeError):
            self.send_error(HTTPStatus.NOT_FOUND, "Asset not found")
            return None

        start = 0
        stop = size
        requested = self.headers.get("Range")
        if requested is not None:
            match = re.fullmatch(r"bytes=(\d{0,18})-(\d{0,18})", requested.strip())
            if match:
                left, right = match.groups()
                if left:
                    start = int(left)
                    stop = min(size, int(right) + 1) if right else size
                else:
                    start = max(0, size-int(right or "0"))
            if not match or start >= stop:
                stream.close()
                self.send_response(HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return None
            self.send_response(HTTPStatus.PARTIAL_CONTENT)
            self.send_header("Content-Range", f"bytes {start}-{stop-1}/{size}")
        else:
            self.send_response(HTTPStatus.OK)
        stream.seek(start)
        self.remaining = stop-start
        self.send_header("Content-Length", str(self.remaining))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Type", self.guess_type(str(path)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        return stream

    def copyfile(self, source, outputfile):
        try:
            while self.remaining:
                block = source.read(min(128*1024, self.remaining))
                if not block:
                    self.close_connection = True
                    break
                self.remaining -= len(block)
                outputfile.write(block)
        except (BrokenPipeError, ConnectionResetError):
            self.close_connection = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("dist"))
    parser.add_argument("--port", type=int, default=8000)
    args = parser.parse_args()
    if not args.directory.is_dir() or not 0 <= args.port <= 65535:
        parser.error("Choose an existing deployment directory and a port in 0..65535")
    handler = partial(GameHandler, directory=str(args.directory.resolve()))
    with ThreadingHTTPServer(("127.0.0.1", args.port), handler) as server:
        print(f"Serving {args.directory.resolve()} on http://127.0.0.1:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
