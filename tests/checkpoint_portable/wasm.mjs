import assert from "node:assert/strict";
import fs from "node:fs";

const { instance } = await WebAssembly.instantiate(fs.readFileSync(process.argv[2]), {});
const api = instance.exports;
const ptr = api.buffer();
const read = n => Buffer.from(new Uint8Array(api.memory.buffer, ptr, n));
fs.writeFileSync("wasm.bin", read(api.fixture(0)));
const input = fs.readFileSync("native.bin");
new Uint8Array(api.memory.buffer, ptr, input.length).set(input);
const result = read(api.fixture(input.length));
assert.deepEqual(input, result);
console.log(`Native to Wasm preserved all ${result.length.toLocaleString("en")} bytes`);
