// Bundle the existing cdylib and our Canvas 2D host. Node and Cargo only.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const target = resolve(process.env.CARGO_TARGET_DIR ?? join(root, "target"));
const out = resolve(process.argv[2] ?? join(root, "dist", "Night Lanes.html"));
if (!out.toLowerCase().endsWith(".html")) throw new Error("Expected an output path ending in .html");
execFileSync(process.env.CARGO ?? "cargo", [
    "build", "--locked", "--release", "--lib", "--target", "wasm32-unknown-unknown",
], {cwd: root, env: {...process.env, CARGO_TARGET_DIR: target}, stdio: "inherit"});

const wasm = readFileSync(join(target, "wasm32-unknown-unknown/release/schwartz_bowling.wasm"));
if (WebAssembly.Module.imports(new WebAssembly.Module(wasm)).length)
    throw new Error("Expected a dependency-free bowling module.");
const web = name => readFileSync(join(root, "web", name), "utf8");
const files = {css: web("game.css"), alley: web("alley.js"), game: web("game.js"), wasm: wasm.toString("base64")};
const html = web("index.html").replace(/@@(\w+)@@/g, (_, key) => files[key]);
mkdirSync(dirname(out), {recursive: true});
writeFileSync(out, html);
console.log(`${out}   ${Buffer.byteLength(html)} bytes, including ${wasm.length} bytes of Wasm`);
