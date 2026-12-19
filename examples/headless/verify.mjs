// Run after both release builds. Uses only Node's standard library.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, statSync } from "node:fs";
import { resolve } from "node:path";
import { gzipSync } from "node:zlib";

const target = resolve(process.env.CARGO_TARGET_DIR ?? "target");
const binary = resolve(target, "release", process.platform === "win32" ? "schwartz-bowling.exe" : "schwartz-bowling");
const bytes = readFileSync(resolve(target, "wasm32-unknown-unknown/release/schwartz_bowling.wasm"));
const start = performance.now();
const { module, instance } = await WebAssembly.instantiate(bytes);
const initMs = performance.now() - start;
assert.deepEqual(WebAssembly.Module.imports(module), []);
const sim = instance.exports;
const wordsPerTick = 1 + 11 * 14;
console.log(`Native: ${statSync(binary).size} bytes`);
console.log(`Wasm: ${bytes.length} bytes, ${gzipSync(bytes, { level: 9 }).length} gzip, zero imports`);

for (const offset of [-1000, -200, 0, 42, 50, 500, 1000]) {
    const stats = JSON.parse(execFileSync(binary, [String(offset)]));
    assert.equal(stats.modules, "physics,scene");
    assert.equal(stats.ticks, 270);
    assert.ok(stats.contacts > 0);
    if (Math.abs(offset) === 1000) assert.equal(stats.pins_down, 0);
    if (offset === 50) assert.equal(stats.pins_down, 10);
    assert.equal(sim.bowl(offset, 0), stats.pins_down);
    assert.equal(sim.contacts(), stats.contacts);
    assert.equal(sim.trace_words(), 0);
    assert.equal(sim.bowl(offset, 1), stats.pins_down);
    assert.equal(sim.contacts(), stats.contacts);
    assert.equal(sim.trace_words(), wordsPerTick * stats.ticks);

    const wasm = Buffer.from(sim.memory.buffer, sim.trace_ptr(), sim.trace_words() * 4);
    const native = execFileSync(binary, [String(offset), "--trace"]);
    assert.equal(wasm.length, native.length);
    const mismatch = wasm.findIndex((byte, i) => byte !== native[i]);
    assert.equal(mismatch, -1, `offset ${offset}, tick ${Math.floor(mismatch / (4 * wordsPerTick))}, byte ${mismatch}`);
    console.log(`${offset} mm: ${stats.pins_down} down, ${stats.contacts} contacts, ${stats.ticks} ticks identical`);
}

if (process.argv.includes("--time")) {
    const times = [];
    for (let i = 0; i < 31; i++) {
        const before = performance.now();
        const pins = sim.bowl(50, 0);
        times.push(performance.now() - before);
        assert.equal(pins, 10);
    }
    const median = times.sort((a, b) => a - b)[15];
    console.log(`Node ${process.version}: ${initMs.toFixed(2)} ms to instantiate from bytes`);
    console.log(`Median of 31 warm 270-tick rolls: ${median.toFixed(2)} ms (Wasm, 50 mm, trace off)`);
}
