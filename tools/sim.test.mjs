// Run from the engine root after building the SDK. No browser or npm packages.
import assert from "node:assert/strict";
import { gunzipSync } from "node:zlib";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const [file, ...combinedFiles] = process.argv.slice(2);
assert(file, "Usage: node tools/sim.test.mjs sim.mjs [combined.mjs ...]");

function embeddedModule(file) {
    const source = readFileSync(file, "utf8");
    const payload = JSON.parse(/\nconst payload=(.+);\r?\n/.exec(source)[1]);
    const data=Buffer.from(payload.wasm,"base64");
    return new WebAssembly.Module(data[0]===0x1f && data[1]===0x8b ? gunzipSync(data) : data);
}

const {PhysicsWorld, modules} = await import(pathToFileURL(file));
assert.deepEqual(modules, ["physics", "physics_api", "scene"]);
const wasm = embeddedModule(file);
assert.deepEqual(WebAssembly.Module.imports(wasm), []);
for (const e of WebAssembly.Module.exports(wasm))
    assert(e.name === "memory" || e.name.startsWith("sim_"), e.name);

// Match examples/headless with the same 50 mm throw, including a mid-roll fork.
function bowling(w) {
    w.addSphere({radius: 0.16, mass: 5, position: [0.05, 0.16, 5],
        velocity: [0, 0, -8], angularVelocity: [-50, 0, 0]});
    for (let row = 0; row < 4; row++) {
        for (let col = 0; col <= row; col++) {
            w.addBox({halfExtents: [0.085, 0.3, 0.085],
                position: [(col - 0.5 * row) * 0.38, 0.3, -0.34 * row]});
        }
    }
    const before = w.step(90);
    const saved = w.snapshot();
    const copy = w.fork();
    const after = w.step(180);
    assert.deepEqual(copy.snapshot(), saved);
    assert.deepEqual(copy.step(180), after);
    assert.deepEqual(copy.snapshot(), w.snapshot());
    copy.dispose();
    assert.equal(before.contacts + after.contacts, 11486);
    assert(before.strongestImpact > 7 && before.impactPosition.every(Number.isFinite));
    const final = w.snapshot();
    assert.equal(final.tick, 270);
    assert.equal(final.bodies.length, 11);
    for (const {rotation: [x, , z]} of final.bodies.slice(1)) assert(1 - 2 * (x*x + z*z) <= 0.5);
    w.restore(JSON.parse(JSON.stringify(saved)));
    assert.deepEqual(w.step(180), after);
    assert.deepEqual(w.snapshot(), final);
    return final;
}

const [lane, empty] = await Promise.all([PhysicsWorld.create(), PhysicsWorld.create({ground: false})]);
const reference = bowling(lane);
lane.clear();
assert.equal(lane.tick, 0);
assert.equal(lane.count, 0);
const dropped = lane.addSphere({position: [0, 2, 0]});
const falling = empty.addSphere({position: [0, 2, 0]});
assert.equal(empty.step(90).contacts, 0);
assert(empty.body(falling).position[1] < -2);
assert(lane.step(90).contacts > 0);
assert(Math.abs(lane.body(dropped).position[1] - 0.5) < 0.02);
lane.dispose();
lane.dispose();
assert.throws(() => lane.step(), /disposed/);
assert.throws(() => lane.body(dropped), /disposed/);
assert.equal(empty.step().tick, 91);
empty.dispose();

// Exercise the exact query after broad phase, off-centre impulses and disable.
const w = await PhysicsWorld.create({gravity: 0, ground: false});
const rod = w.addBody({shape: "box", halfExtents: [2, 0.1, 0.1], mass: 0,
    rotation: [0, 0, Math.sin(Math.PI/8), Math.cos(Math.PI/8)]});
assert.deepEqual(w.querySphere([1.2, 1.2, 0], 0.1), [rod]);
assert.deepEqual(w.querySphere([1.2, -1.2, 0], 0.1), []);
const ball = w.addSphere({position: new Float32Array([0, 4, 0]), mass: 2});
w.applyImpulse(ball, [2, 0, 0], [0, 0.5, 0]);
assert.deepEqual(w.body(ball).velocity, [1, 0, 0]);
assert.equal(w.body(ball).angularVelocity[2], -5);
w.setEnabled(ball, false);
w.step(90);
assert.deepEqual(w.body(ball).position, [0, 4, 0]);
assert.deepEqual(w.querySphere([0, 4, 0], 1), []);
w.setEnabled(ball, true);
w.setVelocity(ball, [0, 1, 0]);
assert.deepEqual(w.body(ball).angularVelocity, [0, 0, 0]);
w.step();
assert(w.body(ball).position[1] > 4);
assert.deepEqual(w.querySphere([0, 4, 0], 1), [ball]);

// Rejections must preserve the live world, including a mid-restore Rust rejection.
const saved = w.snapshot();
const invalid = w.snapshot();
invalid.bodies[1].mass = 0; // A static body cannot carry velocity.
const nan = w.snapshot();
nan.bodies[0].rotation[0] = NaN;
const wrongOrder = w.snapshot();
wrongOrder.bodies.reverse();
for (const fail of [
    () => w.restore(invalid), () => w.restore(nan), () => w.restore(wrongOrder),
    () => w.restore({}), () => w.addSphere({radius: 0}), () => w.addBox({halfExtents: [1, 1]}),
    () => w.addBox({rotation: [0, 0, 0, 0]}), () => w.addSphere({friction: Infinity}),
    () => w.addSphere({position: [1, 2, NaN]}), () => w.addBody({shape: "cylinder"}),
    () => w.addSphere({mass: -1}), () => w.addSphere({raduis: 1}),
    () => w.setEnabled(rod, 0), () => w.applyImpulse(rod, [1, 0, 0]),
    () => w.setVelocity(ball, [1, 2, undefined]), () => w.body(0), () => w.body(3),
    () => w.step(0), () => w.step(1.5), () => w.step(901), () => w.querySphere([0, 0, 0], -1),
]) assert.throws(fail, e => e instanceof RangeError || e instanceof TypeError);
assert.deepEqual(w.snapshot(), saved);
assert.throws(() => new PhysicsWorld({}), TypeError);
await assert.rejects(PhysicsWorld.create({gravity: NaN}), RangeError);
await assert.rejects(PhysicsWorld.create({ground: 1}), TypeError);
w.clear();
const tiny = w.addSphere({radius: 0.005, mass: 0.001});
assert.throws(() => w.applyImpulse(tiny, [1e6, 0, 0]), RangeError);
w.restore(w.snapshot());
assert.deepEqual(w.body(tiny).velocity, [0, 0, 0]);
w.dispose();

function shared(World, instance) {
    const api = instance.exports;
    const a = new World(instance);
    const b = new World(api, {ground: false, gravity: 0});
    const id = b.addSphere({position: [0, 1, 0]});
    const untouched = b.snapshot();
    api.memory.grow(1); // Invalidate any cached ArrayBuffer or typed-array view.
    assert.deepEqual(bowling(a), reference);
    a.dispose();
    assert.deepEqual(b.snapshot(), untouched);
    assert.equal(b.step().contacts, 0);
    assert.deepEqual(b.body(id).position, [0, 1, 0]);
    b.dispose();
}

const instance = new WebAssembly.Instance(wasm);
shared(PhysicsWorld, instance);
const api = instance.exports;
const stale = api.sim_new(0, 0);
api.sim_dispose(stale);
const worlds = Array.from({length: 64}, () => new PhysicsWorld(api));
assert.equal(api.sim_step(stale, 1), -1);
assert.throws(() => new PhysicsWorld(api), RangeError);
for (const item of worlds) item.dispose();
const full = new PhysicsWorld(api);
for (let i = 0; i < 512; i++) full.addBox({mass: 0, position: [i * 2, 0, 0]});
assert.equal(full.querySphere([0, 0, 0], 2000).length, 512);
assert.throws(() => full.addSphere(), RangeError);
full.restore(full.snapshot());
full.dispose();
console.log("Passed headless physics, replay, queries, validation, world limits and disposal.");

for (const path of combinedFiles) {
    const sdk = await import(pathToFileURL(path));
    assert(sdk.modules.includes("renderer"));
    await assert.rejects(sdk.PhysicsWorld.create(), /engine.api/);
    const module = embeddedModule(path);
    const gpu = {};
    for (const imp of WebAssembly.Module.imports(module)) {
        assert.equal(imp.module, "gpu");
        gpu[imp.name] = () => assert.fail("A physics call requested a GPU operation.");
    }
    const instance = new WebAssembly.Instance(module, {gpu});
    const api = instance.exports;
    const ptr = api.transfer(64);
    new Float32Array(api.memory.buffer, ptr, 64).fill(123.5);
    shared(sdk.PhysicsWorld, instance);
    assert(new Float32Array(api.memory.buffer, ptr, 64).every(x => x === 123.5));
    console.log("Passed shared renderer instance and independent transfer buffers in", path);
}
