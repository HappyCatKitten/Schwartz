// Host-only contract tests for the WebGPU observer. No synthetic measurements
// from this file belong in a renderer report.
import assert from "node:assert/strict";
import {fold, negotiate, observe} from "./pass_observer.mjs";

class Adapter {
    features = new Set(["timestamp-query"]);
    requestDevice(descriptor) { return descriptor }
}
class Render {
    draw() {}
    drawIndexed() {}
    drawIndirect() {}
    drawIndexedIndirect() {}
    executeBundles() {}
}
class Compute {
    dispatchWorkgroups() {}
    dispatchWorkgroupsIndirect() {}
}
Object.assign(globalThis,{
    window:globalThis,GPUAdapter:Adapter,GPURenderPassEncoder:Render,GPUComputePassEncoder:Compute,
    GPUBufferUsage:{COPY_DST:1,COPY_SRC:2,QUERY_RESOLVE:4,MAP_READ:8},GPUMapMode:{READ:1}
});
const oldDevice=Adapter.prototype.requestDevice;
for (const supported of [false,true]) {
    const adapter=new Adapter();
    if (!supported) adapter.features.clear();
    negotiate(true);
    assert.deepEqual(adapter.requestDevice({label:"unrelated"}),{label:"unrelated"});
    const input={label:"Schwartz",requiredFeatures:["float32-filterable"]};
    const output=adapter.requestDevice(input);
    assert.equal(output.requiredFeatures.includes("timestamp-query"),supported);
    assert.deepEqual(input.requiredFeatures,["float32-filterable"]);
    assert.equal(window.passDevice.requested,supported);
    assert.equal(Adapter.prototype.requestDevice, oldDevice);
}

function fixture(supported) {
    const events=[];
    const ticks=[2n**60n,2n**60n+2n,0n,0n,5n,5n,7n,6n];
    const gpu={
        features:new Set(supported?["timestamp-query"]:[]),
        createQuerySet() {assert(supported);return {destroy(){}}},
        createBuffer() {
            assert(supported);
            return {async mapAsync(){},getMappedRange(){return new BigUint64Array(ticks).buffer},
                unmap(){},destroy(){}};
        },
        createCommandEncoder() {
            function pass(desc, klass) {
                const w=desc.timestampWrites;
                if (w) events.push([w.beginningOfPassWriteIndex,w.endOfPassWriteIndex]);
                return new klass();
            }
            return {
                beginRenderPass(desc) {return pass(desc,Render)},
                beginComputePass(desc) {return pass(desc,Compute)},
                resolveQuerySet(_,a,b){events.push(["resolve",a,b])},
                copyBufferToBuffer(_,a,__,b,bytes){events.push(["copy",bytes])},
                finish() {return {}}
            };
        },
        queue:{submit(buffers){events.push(["submit",buffers.length])}},
    };
    return {gpu,events};
}

const oldDraw=Render.prototype.draw,oldDispatch=Compute.prototype.dispatchWorkgroups;
for (const [support,request] of [[false,true],[true,false],[true,true]]) {
    const {gpu,events} = fixture(support);
    const oldEncoder=gpu.createCommandEncoder,oldSubmit=gpu.queue.submit;
    const m=observe(gpu,request);
    const expected=support&&request;
    assert.equal(m.enabled,expected);
    const descriptor={label:"repeat"};
    function batch() {
        const e=gpu.createCommandEncoder();
        const a=e.beginRenderPass(descriptor);
        a.draw(3);
        a.drawIndexed(3);
        e.beginRenderPass(descriptor).drawIndexedIndirect();
        e.beginComputePass({label:"group"}).dispatchWorkgroups(1);
        e.beginComputePass({label:"indirect"}).dispatchWorkgroupsIndirect();
        gpu.queue.submit([e.finish()]);
    }
    const p=m.issue(0,batch);
    assert.throws(()=>m.issue(0,batch),/overrun/);
    await m.drain();
    assert.deepEqual(descriptor,{label:"repeat"});
    assert.deepEqual(events,expected?[
        [0,1],[2,3],[4,5],[6,7],["resolve",0,8],["copy",64],["submit",1]
    ]:[["submit",1]]);
    assert.deepEqual(p.map(s=>s.ns), expected?[2,null,0,null]:[null,null,null,null]);
    const f=fold();
    f.frame(p);
    const r=f.finish();
    assert.deepEqual(r.count,{frames:1,render:2,compute:2,draws:3,dispatches:2});
    assert.equal(r.groups[0].frames,1);
    assert.equal(r.groups[0].passes,2);
    assert.equal(r.groups[0].activeFrameMs,null);
    assert.equal(r.groups[1].zeroDuration,+expected);
    assert.equal(r.groups[1].activeFrameMs?.median??null,expected?0:null);
    m.close();
    assert.equal(Render.prototype.draw,oldDraw);
    assert.equal(Compute.prototype.dispatchWorkgroups,oldDispatch);
    assert.equal(gpu.createCommandEncoder,oldEncoder);
    assert.equal(gpu.queue.submit,oldSubmit);
}

const {gpu}=fixture(true);
const m=observe(gpu,true,{limit:1});
assert.throws(()=>m.issue(0,()=>{}),/No GPU submission/);
assert.throws(()=>m.issue(0,()=>{
    const e=gpu.createCommandEncoder();
    e.beginRenderPass({timestampWrites:{}});
}),/Conflicting/);
assert.throws(()=>m.issue(0,()=>{
    const e=gpu.createCommandEncoder();
    e.beginRenderPass().executeBundles([]);
}),/opaque render bundles/);
assert.throws(()=>m.issue(0,()=>{
    const e=gpu.createCommandEncoder();
    e.beginRenderPass();
    e.beginComputePass();
}),/Pass budget/);
assert.throws(()=>m.issue(0,()=>{
    gpu.createCommandEncoder();
    gpu.createCommandEncoder();
}),/second command encoder/);
assert.throws(()=>m.issue(0,()=>{
    const e=gpu.createCommandEncoder();
    e.beginRenderPass();
    e.finish();
    gpu.queue.submit([{}]);
}),/Unexpected GPU submission/);
assert.throws(()=>m.issue(0,()=>{
    const e=gpu.createCommandEncoder();
    e.beginRenderPass();
    const commands=e.finish();
    gpu.queue.submit([commands]);
    gpu.queue.submit([commands]);
}),/Unexpected GPU submission/);
m.close();
const joined=fold();
joined.frame([1,2].map(ns=>({label:"x",kind:"render",counts:{draw:2},ns})));
joined.frame([{label:"x",kind:"render",counts:{draw:8},ns:6}]);
const result=joined.finish();
assert.equal(result.groups[0].activeFrameMs.n,2);
assert.equal(result.groups[0].activeFrameMs.max,.000006);
assert.equal(result.groups[0].commands.draw,12);
assert.equal(result.groups[0].activeFrameMs.median,.000003);
assert.equal(result.groups[0].activeFrameMs.p95,.000006);
// A failed asynchronous readback must propagate on drain and release its slot.
const bad=fixture(true).gpu;
bad.createBuffer=()=>({mapAsync:async()=>{throw Error("Lost device")},destroy(){}});
const fail=observe(bad,true);
function late(){
    const e=bad.createCommandEncoder();
    e.beginComputePass().dispatchWorkgroups(1);
    bad.queue.submit([e.finish()]);
}
for(let i=0;i<2;++i){
    fail.issue(0,late);
    await assert.rejects(fail.drain(),/Lost device/);
}
fail.close();
console.log("PASS WebGPU observer contracts, optional timestamps, command coverage and teardown");
