// Exercise SDK methods and the real Rust scene setters under Node. Only the
// GPU imports are stubs. The browser example exercises the graphics path.
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {gunzipSync} from "node:zlib";
import {pathToFileURL} from "node:url";
import {actors} from "../../web/actors.mjs";
import {waveMachine} from "./wave.mjs";

const sdk = process.argv[2] ? pathToFileURL(process.argv[2]) : new URL("./game.mjs",import.meta.url);
const {Schwartz,modules} = await import(sdk);
const source = await readFile(sdk,"utf8");
const {wasm} = JSON.parse(/\nconst payload=(.+);\r?\n/.exec(source)[1]);
const bytes = Buffer.from(wasm,"base64");
const module = new WebAssembly.Module(bytes[0] === 31 ? gunzipSync(bytes) : bytes);
const gpu = Object.fromEntries(WebAssembly.Module.imports(module).map(({name}) => [name,()=>{}]));
const api = new WebAssembly.Instance(module,{gpu}).exports;
const engine = Object.assign(Object.create(Schwartz.prototype), {api,modules,stats:new Float32Array(64)});
api.init(0);
engine.readScene();

const scene = actors(engine);
assert.throws(() => actors({modules:["physics"]}),/renderer/);
const [a,b] = scene.batch(d => {
    const id = d.add("box",{material:{color:[1,0,0]}});
    const lamp = d.add("lamp",{link:id,castShadow:false});
    d.camera({position:[0,1,7],target:[0,1,0],fov:48});
    return [id,lamp];
});
assert.equal(scene.camera().fov,48);
assert.equal(scene.camera().pitch,0);
api.memory.grow(1);
scene.set(a,{position:new Float32Array([1,2,3]),material:{metal:0.5}});
engine.readScene();
const copy = scene.get(a);
assert.deepEqual(copy.position,[1,2,3]);
copy.material.color[0]=0;
assert.deepEqual(scene.get(a).material.color,[1,0,0]);
assert.equal(scene.get(a).material.metal,0.5);
assert.equal(scene.get(b).link,a);
assert.equal(scene.get(b).castShadow,false);

const before = scene.camera();
assert.throws(() => scene.batch(d => {
    d.set(a,{visible:false});
    d.camera({fov:73});
    d.remove(a);
}),/linked/);
assert.deepEqual(scene.camera(),before);
assert(scene.get(a).visible);
assert.throws(() => scene.set(a,{position:[0,NaN,0]}),/position/);
assert.throws(() => scene.set(a,{material:{roughnes:0.4}}),/roughnes/);
assert.throws(() => scene.add("fir"),/flora/);
assert.throws(() => scene.set(b,{action:"hover"}),/gameplay/);
assert.throws(() => scene.batch(async () => {}),/synchronous/);

// Submit duplicate IDs so the Rust side rejects the whole update.
engine.updateActors = function() {
    this.addActor(this.actors[0]);
    Schwartz.prototype.updateActors.call(this);
};
assert.throws(() => scene.add("cone"),/Invalid actor/);
delete engine.updateActors;
assert.deepEqual(scene.ids(),[a,b]);
engine.readScene();
assert.deepEqual(scene.ids(),[a,b]);
scene.batch(d => { d.remove(a); d.set(b,{link:0}); });
assert.equal(scene.get(b).kind,"lamp");
assert.throws(() => scene.get(a),/Unknown actor/);
const c = scene.add("sphere");
assert(c > b && c !== a);
scene.batch(d => { d.remove(b); d.remove(c); });
const pose = waveMachine(scene);
pose(0.7,1.5);
engine.readScene();
assert.equal(scene.ids().filter(id => scene.get(id).kind === "sphere").length,38);
if (modules.includes("rect_lights")) {
    const panel = scene.add("rectLight", {
        size:[.32,.01,1], rotation:[-60,90,180], range:4,
        material:{glow:3.25, color:[.8,1,.95]}
    });
    engine.readScene();
    const row = () => engine.actors.find(a => a[0] === panel);
    assert.deepEqual(row().slice(1,3),[15,512]);
    assert.equal(scene.get(panel).kind,"rectLight");
    assert.deepEqual(scene.get(panel).size,[.32,.01,1].map(Math.fround));
    assert.deepEqual(scene.get(panel).rotation,[-60,90,180]);
    scene.set(panel,{castShadow:false,material:{glow:7}});
    engine.readScene();
    assert.equal(row()[2],516);
    assert.equal(scene.get(panel).material.glow,7);
    assert.throws(() => scene.set(panel,{size:[.3,.01,2]}),/size/);
    assert.throws(() => scene.add("rectLight",{size:[1,0,1]}),/size/);
    assert.equal(scene.get(panel).kind,"rectLight");
    scene.remove(panel);
} else {
    assert.throws(() => scene.add("rectLight"),/rect_lights/);
}
console.log("Passed named actors, camera, stable IDs, rollback, SDK validation and wave poses.");
