#!/usr/bin/env node
// Validate paired still and motion captures and condense the per-frame logs.
// Read archive directories from the six root chunks without copying the scene.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFileSync,writeFileSync} from "node:fs";
import {join} from "node:path";
import {parseArgs} from "node:util";
import {gunzipSync} from "node:zlib";
import {views} from "../../tests/showcase/cove_views.mjs";
import {levelEvents} from "../../tests/showcase/shore_metrics.mjs";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    route:{type:"string"},pilot:{type:"string"},isolate:{type:"string"},focus:{type:"string"},
    out:{type:"string"},strict:{type:"boolean"}
}});
const sha=b=>createHash("sha256").update(b).digest("hex");
const html=readFileSync(join(arg.site,"index.html"),"utf8");
const {network}=JSON.parse(html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
const json=file=>JSON.parse(readFileSync(file,"utf8"));
const sum=items=>items.reduce((a,b)=>a+b,0);

const catalogs=new Map(network.geometry.models.map(({slot,parts})=>{
    const [hash,n,raw]=parts[0];
    assert.match(hash,/^[a-f0-9]{64}$/);
    assert.ok(raw>=128&&raw<=16*1024*1024);
    const compressed=readFileSync(join(arg.site,"chunks",hash+".bin"));
    assert.equal(compressed.length,n);
    assert.equal(sha(compressed),hash);
    const bytes=gunzipSync(compressed,{maxOutputLength:raw});
    assert.equal(bytes.length,raw);
    assert.equal(bytes.readUInt32LE(8),parts.length);
    const sizes=parts.map((_,i)=>{
        const record=64+i*64;
        // Each vertex has twelve floats. Each triangle has three u32 indices.
        return bytes.readUInt32LE(record+44)*48+bytes.readUInt32LE(record+40)*12;
    });
    const parent=parts.map((_,i)=>bytes.readUInt32LE(64+i*64+32));
    assert.ok(parent.every((p,i)=>!i||p<i),"Cyclic or out-of-range parent");
    return [slot,{sizes,parent,sourceTriangles:bytes.readUInt32LE(64+60)}];
}));

function storage(frame){
    const used=new Map();
    for(const key of frame.chosen){
        const [slot,id]=key.split("/").map(Number);
        if(!used.has(slot))used.set(slot,new Set());
        used.get(slot).add(id);
    }
    const rows=Array.from(catalogs,([slot,{sizes,sourceTriangles}])=>({
        slot,copies:used.get(slot)?.size??0,pages:sizes.length,root:sizes[0],
        detail:sum(sizes.slice(1)),sourceTriangles
    }));
    assert.equal(sum(rows.map(r=>r.copies*r.sourceTriangles)),frame.sourceTriangles,
        "An entirely culled placement cannot be reconstructed from this capture");
    return {rows,perPlacementBytes:sum(rows.map(r=>r.root+r.copies*r.detail)),
        uniqueBytes:sum(rows.map(r=>r.root+(r.copies?r.detail:0)))};
}

function checkError(stats,size,max){
    const {peak,changedPixels,over12,mean}=stats;
    assert.ok(Number.isInteger(peak)&&peak>=0&&peak<=max);
    assert.ok(Number.isInteger(changedPixels)&&changedPixels>=0&&changedPixels<=size);
    assert.ok(Number.isInteger(over12)&&over12>=0&&over12<=changedPixels);
    assert.equal(peak>12,over12>0);
    assert.equal(peak>0,changedPixels>0);
    assert.ok(mean>=0&&mean<=peak);
}

function describe(name,info,ref,run){
    assert.equal(info.motion.length,run.steps+1);
    const size=run.width*run.height;
    const frames=[info.still,...info.motion],controls=[ref.still,...ref.motion];
    assert.equal(controls.length,frames.length);
    const cap=run.trials[name].budget;
    for(const [i,s] of frames.entries()){
        assert.deepEqual(s.camera,controls[i].camera);
        assert.equal(s.silhouette.reference,controls[i].silhouettePixels);
        assert.equal(s.silhouette.candidate,s.silhouettePixels);
        assert.ok(s.silhouette.over1<=s.silhouette.unmatched);
        assert.ok(s.gpuBytes<=cap.bytes&&s.resident<=cap.pages);
        checkError(s.error,size,255);
        if(i>1)checkError(s.temporal,size,510);
    }
    const still=info.still;
    const moving=info.motion.slice(1);
    assert.ok(moving.length&&moving.every((s,i)=>s.camera.some((val,k)=>val!==info.motion[i].camera[k])));
    const peak=Math.max(...moving.map(s=>s.temporal.peak));
    const worst=moving.findIndex(s=>s.temporal.peak===peak);
    assert.equal(info.worst.frame,worst+1);
    assert.equal(info.worst.peak,peak);
    const average=rows=>+(sum(rows)/rows.length).toFixed(7);
    return {
        still:{...still.error,silhouette:still.silhouette,triangles:still.triangles,
            limited:still.limited,gpuBytes:still.gpuBytes,fetched:still.fetched},
        motion:{
            frames:moving.length,meanError:average(moving.map(s=>s.error.mean)),
            peakError:Math.max(...moving.map(s=>s.error.peak)),
            worstEdge:Math.max(...moving.map(s=>s.silhouette.max)),
            maxUnmatched:Math.max(...moving.map(s=>s.silhouette.unmatched)),
            added:sum(moving.map(s=>s.pages.added.length)),
            removed:sum(moving.map(s=>s.pages.removed.length)),
            changes:moving.filter(s=>s.pages.added.length+s.pages.removed.length).length,
            levelEvents:levelEvents(moving,catalogs),
            meanResidualChange:average(moving.map(s=>s.temporal.mean)),peakResidualChange:peak,
            peakFrame:worst+1,over12:sum(moving.map(s=>s.temporal.over12)),
            peakGpuBytes:Math.max(...moving.map(s=>s.gpuBytes))
        }
    };
}

function diagnostics(a,b){
    for(const field of ["width","height","source","device","samples","steps","profile","backend"])
        assert.equal(a[field],b[field]);
    assert.equal(a.source,sha(html));
    const {baseline}=a.trials;
    assert.deepEqual(baseline.results.lagoon.still.error,b.trials.baseline.results.lagoon.still.error);
    const arms={};
    for(const [name,trial] of Object.entries({...a.trials,...b.trials})){
        if(trial.options.resident)continue;
        const s=trial.results.lagoon.still;
        assert.deepEqual(s.camera,baseline.results.lagoon.still.camera);
        checkError(s.error,a.width*a.height,255);
        arms[name]={...s.error,unmatched:s.silhouette.unmatched,maxEdge:s.silhouette.max,
            triangles:s.triangles,limited:s.limited,fetched:s.fetched,gpuBytes:s.gpuBytes,
            slots:trial.options.slots,noSun:trial.options.noSun,budget:trial.options.budget};
    }
    return {width:a.width,height:a.height,samples:a.samples,budget:baseline.budget,
        accounting:storage(baseline.results.lagoon.still),arms};
}

const run=json(arg.route);
assert.equal(run.source,sha(html));
assert.equal(run.profile,"full");
assert.equal(run.backend,"webgpu");
assert.ok(run.steps>0&&run.samples>0);
assert.ok(run.candidate&&run.control!==run.candidate);
const {resident,baseline,fixed}=run.trials;
const finalError=fixed.options.budget?.errorPx??baseline.budget.errorPx;
assert.deepEqual({...baseline.budget,errorPx:finalError},fixed.budget);
assert.deepEqual(baseline.options,{});
assert.deepEqual(fixed.options,fixed.options.budget?
    {candidate:true,budget:{errorPx:finalError}}:{candidate:true});
assert.ok(resident.options.resident);
const output={device:run.device,width:run.width,height:run.height,profile:run.profile,backend:run.backend,
    raster:run.raster,demand:run.demand,samples:run.samples,steps:run.steps,source:run.source,
    control:run.control,candidate:run.candidate,budget:baseline.budget,finalError,
    motion:{lateral:.85*(run.travel??1),forward:1.25*(run.travel??1)},views:{}};
for(const {name} of views){
    const ref=resident.results[name];
    const before=describe("baseline",baseline.results[name],ref,run);
    const after=describe("fixed",fixed.results[name],ref,run);
    output.views[name]={camera:ref.still.camera,before,after};
}
if(arg.pilot||arg.isolate)output.diagnostics=diagnostics(json(arg.pilot),json(arg.isolate));
if(arg.focus){
    const focus=json(arg.focus);
    for(const field of ["source","device","control","candidate","width","height","backend","samples"])
        assert.equal(focus[field],run[field]);
    const probe={steps:focus.steps,lateral:0.85*focus.travel,forward:1.25*focus.travel,views:{}};
    const ref=focus.trials.resident;
    for(const view of ["lagoon","bay"]){
        const row=probe.views[view]={};
        for(const trial of ["baseline","fixed","half"]){
            const tr=focus.trials[trial];
            const expected={...baseline.budget,errorPx:trial==="half"?0.5:baseline.budget.errorPx};
            assert.deepEqual(tr.budget,expected);
            const {still,motion}=describe(trial,tr.results[view],ref.results[view],focus);
            row[trial]={mean:still.mean,peak:still.peak,unmatched:still.silhouette.unmatched,
                changes:motion.changes,levelEvents:motion.levelEvents,
                peakResidualChange:motion.peakResidualChange,
                meanResidualChange:motion.meanResidualChange,triangles:still.triangles,fetched:still.fetched};
        }
        if(arg.strict){
            assert.ok(row.baseline.changes>0&&row.half.changes>0);
            assert.ok(row.half.peakResidualChange<row.baseline.peakResidualChange);
        }
    }
    output.thresholdProbe=probe;
}
if(arg.strict){
    const {before,after}=output.views.lagoon;
    assert.ok(before.still.limited>0&&after.still.limited===0);
    assert.ok(after.still.peak<before.still.peak&&after.still.mean<before.still.mean);
    assert.ok(after.still.silhouette.unmatched<before.still.silhouette.unmatched);
    assert.ok(after.motion.meanResidualChange<before.motion.meanResidualChange);
    if(output.diagnostics){
        const {accounting,budget,arms}=output.diagnostics;
        assert.ok(accounting.perPlacementBytes>budget.bytes&&accounting.uniqueBytes<=budget.bytes);
        assert.equal(arms.bytes.limited,0);
        assert.equal(arms.triangles.limited,arms.baseline.limited);
        assert.equal(arms.zero.limited,arms.baseline.limited);
    }
}
const data=JSON.stringify(output,null,2)+"\n";
if(arg.out)writeFileSync(arg.out,data);
else process.stdout.write(data);
