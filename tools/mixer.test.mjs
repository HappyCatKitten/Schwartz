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
async function spatialAndMusic(Mixer) {
    const wall = {center:[0,0,-3],size:[4,3,0.27]};
    const clear = await Mixer.create(), blocked = await Mixer.create();
    const source = [0,0,-6];
    for (const m of [clear,blocked]) m.playAt("splash",source);
    blocked.setWalls([{...wall,size:[0.27,3,4],rotation:[0,90,0]}]);
    for (const bad of [false,{},Array(33).fill(wall),[{...wall,size:[4,3,0]}],
        [{...wall,rotation:[0,NaN,0]}],[{...wall,absorption:-1}]])
        assert.throws(()=>blocked.setWalls(bad));
    const a=energy(clear.render(4096)), b=energy(blocked.render(4096));
    assert(b[0]>0 && b[0]<0.04*a[0],"No wall attenuation");
    assert.equal(blocked.api.mixer_walls(33),0);
    blocked.setWalls([]);
    blocked.setWalls(null);
    clear.dispose(); blocked.dispose();

    const m=await Mixer.create(), reference=await Mixer.create();
    const N=21119, cap=5243;
    const pcm=Float32Array.from({length:2*N},(_,i)=>0.37*Math.sin(i*0.058));
    assert.throws(()=>m.setMusicGain(1));
    m.configureMusic(cap,0.8);
    reference.configureMusic(N,0.8);
    assert.equal(reference.pushMusic(pcm),N);
    for(const bad of [NaN,0,-1,524289,1.01,2**32,"3"])
        assert.throws(()=>m.configureMusic(bad),RangeError);
    for(const gain of [-1,NaN,Infinity,2.01])
        assert.throws(()=>m.configureMusic(1,gain),RangeError);
    for(const bad of [[],new Float32Array(1),new Float32Array(m.api.memory.buffer,0,2)])
        assert.throws(()=>m.pushMusic(bad),TypeError);
    assert.equal(m.api.mixer_music_configure(524289,1),0);
    assert.equal(m.api.mixer_music_push(4097),0);
    assert.equal(m.musicStats().capacity,cap);
    let read=0, written=0, i=0;
    while(read<N){
        const sent=m.pushMusic(pcm.subarray(2*written));
        assert.equal(sent,Math.min(N-written,cap-(written-read)));
        written+=sent;
        const n=Math.min(written-read,[127,4096,1,313,719][i%5]);
        if (i===2) m.api.memory.grow(1);
        assert.deepEqual(m.render(n),reference.render(n),"Different PCM over a ring wrap");
        read+=n;
        ++i;
    }
    assert.deepEqual(m.musicStats(),{capacity:cap,queued:0,played:N,missing:0,
        underruns:0,starved:false,ended:false});
    m.render(27);
    assert(m.render(256).slice(-200).every(s=>s===0));
    assert.equal(m.musicStats().missing,283);
    assert.equal(m.musicStats().underruns,1);
    assert.equal(m.musicStats().starved,true);
    m.setMusicGain(1);
    assert.equal(m.pushMusic(pcm.subarray(0,600)),300);
    m.finishMusic();
    assert.equal(m.pushMusic(pcm),0);
    assert(energy(m.render(512))[1]>0);
    assert.equal(m.musicStats().ended,true);
    assert.equal(m.musicStats().underruns,1);
    m.stopMusic();
    assert.equal(m.musicStats().capacity,0);
    const api=m.api;
    m.dispose();
    assert.throws(()=>m.musicStats(),/disposed/);
    assert.equal(api.mixer_music_push(1),0);
    assert.equal(api.mixer_music_configure(128,1),0);
    assert.equal(api.mixer_walls(0),0);
    reference.dispose();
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
    await spatialAndMusic(Mixer);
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
    console.log("Passed wall filtering, PCM streaming, positional cues, controls, block sizes, shared memory and disposal for",modules.join(", "));
}
