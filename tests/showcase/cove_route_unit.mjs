// CPU-only coverage for the diagnostics used by both hardware runners.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {checkCut} from "./cove_route_probe.mjs";

const cache={resident:3,gpuBytes:1234,budget:{pages:3,bytes:2048}};
const leaf={slot:46,object:1,generation:7,page:0,parent:-1,depth:0,
    selected:true,visible:true,split:false,terminal:true,occluded:false};
const cmd={handle:1,indices:6,first:0,capacity:1,count:1,mask:1,firstIndex:0,baseVertex:0,firstInstance:0};
const mixed={
    nodes:[{...leaf,selected:false,split:true,terminal:false},
        {...leaf,page:1,parent:0,depth:1},
        {...leaf,page:2,parent:0,depth:1,selected:false,occluded:true}],
    commands:[{...cmd,count:0,mask:0},{...cmd,first:1,handle:2},{...cmd,first:2,handle:3,count:0,mask:0}],
    candidates:3,views:1,indirectCalls:3,triangleLimit:4,pages:1,triangles:2,occluded:1
};
const s=checkCut(mixed,cache,0);
assert.deepEqual([s.roots,s.visible,s.depth,s.selected.length,s.blocked.length],[1,2,1,1,1]);
const packed={
    nodes:Array.from({length:33},(_,i)=>({...leaf,object:i+1})),
    commands:[{...cmd,capacity:32,count:32,mask:0xffffffff},{...cmd,first:32}],
    candidates:33,views:33,indirectCalls:2,triangleLimit:66,pages:33,triangles:66,occluded:0
};
assert.equal(checkCut(packed,cache,3).selected.length,33);
assert.equal(checkCut(null,cache,0).visible,0);
const reject=[
    c=>c.nodes[2].occluded=false,
    c=>c.nodes[1].parent=1,
    c=>c.nodes[2].generation=2,
    c=>c.nodes[0].page=99,
    c=>c.nodes[1].occluded=true,
    c=>c.nodes[0].split=false,
    c=>c.nodes[2].object=3,
    c=>c.nodes[2].page=1,
    c=>c.nodes[0].terminal=true,
    c=>c.commands[1].mask=3,
    c=>c.commands[1].mask=0,
    c=>c.commands[1].count=0,
    c=>c.commands[1].handle=0,
    c=>c.commands[0].capacity=0,
    c=>c.commands[0].indices=4,
    c=>c.commands[2].first=1,
    c=>c.commands[2].firstIndex=1,
    c=>c.triangleLimit=1,
    c=>c.occluded=0
];
for(const change of reject){
    const c=structuredClone(mixed);
    change(c);
    assert.throws(()=>checkCut(c,cache,0));
}
assert.throws(()=>checkCut(mixed,cache,3),/root budget/);
assert.throws(()=>checkCut(packed,{...cache,resident:2},3),/Unpinned root/);
assert.throws(()=>checkCut(packed,{...cache,gpuBytes:2049},3),/Over budget/);
assert.throws(()=>checkCut(null,{...cache,instances:1},0),/Lost indirect/);
console.log(JSON.stringify({rejected:reject.length+4,packed:33,mixed:3}));

// A failed GPU mask resize skips depth filtering for the frame. The next
// smaller view may share its dimensions with the now-destroyed old mask.
const source=["geometry-feedback","geometry-traversal"].map(name=>
    readFileSync(new URL("../../web/"+name+".js",import.meta.url),"utf8")).join("\n");
const Traversal=runInNewContext(source+"\nGeometryTraversal",{GPUBufferUsage:{STORAGE:1}});
const live=new Set();
let refused=false;
const gpu={createBuffer({size}){
    if(refused)throw Error("Workspace refused");
    const buffer={size,destroy(){assert(live.delete(buffer))}};
    live.add(buffer);return buffer;
}};
const jobs={host:{gpu},bindings:[{}]};
const walk=new Traversal(jobs);
walk.setEnabled(true,true);
walk.ensure("rootMask",48);
assert.equal(walk.stats().rootMaskBytes,64);
refused=true;
assert.throws(()=>walk.ensure("rootMask",128),/refused/);
assert.equal(live.size,0);
assert.equal(walk.stats().rootMaskBytes,0);
refused=false;
walk.ensure("rootMask",32);
assert(live.has(walk.rootMask));
walk.setEnabled(true,false);
assert.equal(live.size,0);
assert.equal(walk.stats().rootMaskBytes,0);
assert.equal(jobs.bindings.length,0);
