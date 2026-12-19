"""Cross-load one running game in native Rust and Node's WebAssembly runtime."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def main():
    with tempfile.TemporaryDirectory(prefix="schwartz-checkpoint-") as name:
        work = Path(name)
        target = Path(os.environ.get("CARGO_TARGET_DIR", work / "target")).resolve()
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))

        def run(*cmd):
            subprocess.run(cmd, check=True, cwd=work, env=env)

        for file in ("native.rs", "fixture.rs", "wasm.mjs"):
            shutil.copyfile(HERE / file, work / file)
        (work / "Cargo.toml").write_text(
            f"""[package]
name = "checkpoint-cross"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
schwartz = {{ path = {json.dumps(str(ROOT), ensure_ascii=False)}, features = ["checkpoint", "constraints"] }}

[lib]
path = "fixture.rs"
crate-type = ["rlib", "cdylib"]

[[bin]]
name = "checkpoint-cross"
path = "native.rs"

[profile.dev]
opt-level = 1
""", encoding="utf-8"
        )
        wasm = "wasm32-unknown-unknown"
        run("cargo", "build", "--offline", "--bin", "checkpoint-cross")
        run("cargo", "build", "--offline", "--lib", "--target", wasm)
        native = target / "debug" / ("checkpoint-cross.exe" if os.name == "nt" else "checkpoint-cross")
        run(native, "native.bin")
        run(os.environ.get("NODE", "node"), "wasm.mjs", target / wasm / "debug" / "checkpoint_cross.wasm")
        run(native, "native2.bin", "wasm.bin")
        saved = (work / "wasm.bin").read_bytes()
        if not saved or saved != (work / "native2.bin").read_bytes():
            raise RuntimeError("Wasm to native round trip changed the checkpoint")
        print(f"Wasm to native preserved all {len(saved):,} bytes")


if __name__ == "__main__":
    main()
