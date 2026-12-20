import test from "node:test";
import assert from "node:assert/strict";
import {comparePixels,compareEdges,pageDelta,levelEvents} from "./shore_metrics.mjs";

test("RGB differences ignore alpha and count each pixel once",()=>{
    const ref=Buffer.from([10,10,10,255,1,1,1,0,0,0,0,0]);
    const now=Buffer.from([10,10,10,0,13,12,10,0,13,14,15,0]);
    const {metrics,map}=comparePixels(ref,now,3,null,true);
    assert.deepEqual(metrics,{mean:8.2222222,peak:15,worst:[2,0],changedPixels:2,
        over12:1,percentOver12:33.333333});
    assert.equal(map.length,ref.length);
    assert.equal(map[8],255);
    assert.throws(()=>comparePixels(ref,now,2));
    assert.throws(()=>comparePixels(ref,now.subarray(4),3));
});

test("camera motion common to both frames cancels from signed residual",()=>{
    const prior={reference:[1,3,5,0],candidate:[7,7,9,0]};
    const steady=comparePixels([40,40,40,0],[46,44,44,0],1,prior);
    assert.equal(steady.metrics.peak,0);
    const reverse=comparePixels([40,40,40,0],[34,36,36,0],1,prior);
    assert.equal(reverse.metrics.peak,12);
    const full=comparePixels([255,0,0,0],[0,0,0,0],1,
        {reference:[0,0,0,0],candidate:[255,0,0,0]});
    assert.equal(full.metrics.peak,510);
});

test("silhouette distances are symmetric and retain unmatched edges",()=>{
    const still=compareEdges([1,5],[1,5],4,3);
    assert.equal(still.metrics.max,0);
    const {metrics,map}=compareEdges([0,5],[5,11],4,3,true);
    assert.equal(metrics.unmatched,2);
    assert.equal(metrics.over1,2);
    assert.equal(metrics.max,2.2361);
    assert.equal(map.length,48);
    assert.deepEqual(compareEdges([5,11],[0,5],4,3).metrics,metrics);
    assert.throws(()=>compareEdges([],[],4,3));
    assert.throws(()=>compareEdges([12],[1],4,3));
});

test("nearest-row acceleration agrees with exhaustive Euclidean search",()=>{
    let seed=137;
    const random=()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/2**32;};
    const w=17,h=13;
    for(let i=0;i<20;i++){
        const edge=()=>Array.from({length:w*h},(_,k)=>k).filter(()=>random()<.11);
        const a=edge(),b=edge();
        const dist=(x,y)=>x.map(p=>Math.min(...y.map(q=>
            Math.hypot(p%w-q%w,Math.floor(p/w)-Math.floor(q/w)))));
        const all=[...dist(a,b),...dist(b,a)].sort((x,y)=>x-y);
        const result=compareEdges(a,b,w,h).metrics;
        assert.equal(result.mean,+(all.reduce((sum,d)=>sum+d,0)/all.length).toFixed(7));
        assert.equal(result.max,+all.at(-1).toFixed(4));
        assert.equal(result.p95,+all[Math.ceil(.95*all.length)-1].toFixed(4));
    }
});

test("selected page identifiers preserve repeated placements",()=>{
    const delta=pageDelta(["9/2/0","9/3/0"],["9/2/1","9/2/2","9/3/0"]);
    assert.deepEqual(delta,{added:["9/2/1","9/2/2"],removed:["9/2/0"]});
});

test("parent replacements are separate from visibility and placement changes",()=>{
    const catalogs=new Map([[9,{parent:[0xffffffff,0,0,1,1,2,2]}]]);
    const movement=[
        {pages:{added:["9/8/1","9/8/2"],removed:["9/8/0"]},temporal:{peak:44}},
        {pages:{added:["9/7/0"],removed:["9/8/2"]},temporal:{peak:27}},
        {pages:{added:["9/8/0"],removed:["9/8/4"]},temporal:{peak:3}},
    ];
    assert.deepEqual(levelEvents(movement,catalogs),[
        {step:1,slot:9,object:8,direction:"refine",parent:0,descendants:[1,2],peakResidualChange:44},
        {step:3,slot:9,object:8,direction:"coarsen",parent:0,descendants:[4],peakResidualChange:3}
    ]);
});
