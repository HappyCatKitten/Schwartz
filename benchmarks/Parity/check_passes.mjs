#!/usr/bin/env node
// Compare the raw texture digest and settings against an unhooked control
// and the independent replay. Only a subset of replay frames has digests.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";

const files=process.argv.slice(2);
assert(files.length===3,"Usage: check_passes.mjs control.json passes.json replay.json");
const [control, observed, replay]=files.map(f=>JSON.parse(readFileSync(f,"utf8")));
const {meta}=replay;
assert.equal(control.mode,"control");
assert(observed.mode==="timestamps"||observed.mode==="counts");
assert.equal(observed.controlMatched,true);
assert.equal(control.timestamps.active,false);
assert.equal(control.passData,null);
assert.equal(observed.timestamps.active,observed.timestamps.status==="enabled");
if(observed.mode==="counts")assert.equal(observed.timestamps.active,false);
assert(Number.isInteger(observed.start)&&observed.start>=0);
assert(Number.isInteger(observed.stop)&&observed.stop>observed.start);
for (const key of ["indexSha256","routeSha256","backend","adapter","quality","taa",
                   "warmup","browser"]) {
    assert.equal(observed[key],control[key],"Control mismatch: "+key);
    assert.equal(observed[key],meta[key],"Independent replay mismatch: "+key);
}
assert.equal(observed.route,meta.name);
assert.deepEqual([observed.width,observed.height],meta.size);
assert.equal(observed.readback,"GPU texture RGBA8");
assert.equal(observed.readback,control.readback);
assert.deepEqual(observed.flags,control.flags);
assert.deepEqual([control.width,control.height],meta.size);
assert.match(observed.imageSha256,/^[a-f0-9]{64}$/);
assert.equal(observed.imageSha256,control.imageSha256);
const image=replay.captures.find(c=>c.frame===observed.stop-1);
if(observed.stop===meta.frames)assert(image,"Independent replay lacks final digest");
if(image)assert.equal(observed.imageSha256,image.sha256,"Independent pixels differ");
assert.equal(control.route,meta.name);
assert.equal(observed.start,control.start);
assert.equal(observed.stop,control.stop);
assert(observed.stop<=meta.frames);
assert.deepEqual(observed.engine,control.engine);
const {count,groups}=observed.passData;
assert.equal(count.frames,observed.stop-observed.start);
const totals={render:0,compute:0,draws:0,dispatches:0};
for (const g of groups){
    assert(g.frames>0&&g.frames<=count.frames&&g.passes>=g.frames);
    assert(g.kind==="render"||g.kind==="compute");
    totals[g.kind]+=g.passes;
    for(const [command,v] of Object.entries(g.commands)){
        assert(Number.isInteger(v)&&v>0);
        assert.equal(command.startsWith("draw"),g.kind==="render");
        totals[g.kind==="render"?"draws":"dispatches"]+=v;
    }
    const n=g.activeFrameMs?.n??0;
    if(n){
        const {mean,median,p95,p99,max}=g.activeFrameMs;
        assert([mean,median,p95,p99,max].every(t=>Number.isFinite(t)&&t>=0));
        assert(median<=p95&&p95<=p99&&p99<=max&&mean<=max);
    }else assert.equal(g.activeFrameMs,null);
    assert(n<=g.frames&&g.frames-n<=g.missingTimestamps);
    assert(g.zeroDuration+g.missingTimestamps<=g.passes);
    if(!observed.timestamps.active)assert.equal(g.missingTimestamps,g.passes);
}
for (const k in totals)assert.equal(count[k],totals[k],"Group tally mismatch: "+k);
// In this specific stock player the engine includes compute calls in draws.
assert.equal(count.render+count.compute,observed.engine.logicalPasses);
assert.equal(count.draws+count.dispatches,observed.engine.draws);
console.log("PASS",observed.route,count.frames,"frames",count.draws,"draws",
    count.dispatches,"dispatches, matching control pixels and independent route parameters",
    image?"and pixels":"(no independent end frame)");
