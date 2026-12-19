// Run with the headless audio SDK and optionally the audio,physics SDK.
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";

function energy(samples) {
    const pair = [0,0];
    for (let i=0; i<samples.length; ++i) {
        const sample = samples[i];
        assert(Number.isFinite(sample) && Math.abs(sample) <= 1);
        pair[i%2] += sample * sample;
    }
    return pair;
}
const names = process.argv.slice(2);
assert(names.length, "Provide one or more SDK paths");
let reference;
for (const name of names) {
    const {Mixer, modules, PhysicsWorld, Sound, createEngine} = await import(pathToFileURL(name));
    assert(modules.includes("audio"));
    assert(!modules.includes("renderer"));
    assert.equal(Sound,undefined);
    assert.equal(createEngine,undefined);
    assert(Object.isFrozen(Mixer.events));
    const a=await Mixer.create(), b=await Mixer.create(48000);
    assert.equal(a.sampleRate,48000);
    assert.throws(()=>new Mixer(a.api),/already/);
    for(const bad of [0,7999,192001,48000.5,NaN,"48000"])
        await assert.rejects(Mixer.create(bad), RangeError);
    const p=[3,0,-1];
    a.playAt("beacon",p);
    b.playAt("beacon",p);
    const first=a.render(4096);
    const [left,right]=energy(first);
    assert(right > left*3 && right > 0.1, "Right-hand cue");
    const small=new Float32Array(2*128);
    for(let i=0;i<32;++i) {
        assert.equal(b.renderInto(small),small);
        assert.deepEqual(small,first.subarray(i*256,(i+1)*256),"Split block");
    }
    if (reference) assert.deepEqual(reference, first,"Different DSP under extra features");
    else reference=first.slice();
    a.setListener([0,0,0],Math.PI);
    a.render(4096);
    const [leftAfter,rightAfter]=energy(a.render(4096));
    assert(leftAfter > rightAfter*2,"Listener turned around");
    b.api.memory.grow(1);
    energy(b.renderInto(small, Mixer.events.win | Mixer.events.pickup));
    for (const rate of [8000,44100,192000]) {
        const m=await Mixer.create(rate);
        assert.equal(m.sampleRate,rate);
        m.setAmbience(1,0.5,-1);
        for (const type of ["beacon","switch","impact","splash"]) m.playAt(type,[-3,1,2],2);
        for (let i=0;i<12;i++) assert(energy(m.render(4096,127))[0] > 0);
        m.dispose();
    }
    for (const bad of [0,-5,0.1,4097,Infinity,null]) assert.throws(()=>a.render(bad));
    for (const bad of [1.1,128,-1,"1"]) assert.throws(()=>a.render(128,bad));
    for (const bad of [[],new Float32Array(3),new Float32Array(a.api.memory.buffer,0,8)])
        assert.throws(()=>a.renderInto(bad));
    assert.throws(()=>a.playAt("missing",p));
    assert.throws(()=>a.playAt("switch",p,-1));
    assert.throws(()=>a.setListener([Infinity,0,0]));
    assert.throws(()=>a.setListener([1,0]));
    assert.throws(()=>a.setAmbience(0,0,-2));
    assert.equal(a.api.mixer_render(4097,0),0);
    const api=a.api;
    const world=PhysicsWorld && new PhysicsWorld(api);
    const id=world?.addSphere({position:[0,5,0]});
    a.dispose();a.dispose();
    assert.throws(()=>a.playAt("beacon",p),/disposed/);
    assert.throws(()=>a.render(1),/disposed/);
    assert.equal(api.mixer_render(32,0),0);
    const c=new Mixer(api);
    if (world) {
        world.step(15);
        assert(world.body(id).position[1]<5);
        world.dispose();
    }
    c.playAt("beacon",p);
    assert.deepEqual(c.render(4096),first,"Fresh stream and retained samples");
    b.dispose();c.dispose();
    console.log("Passed positional cues, controls, block sizes, shared memory and disposal for",modules.join(", "));
}
