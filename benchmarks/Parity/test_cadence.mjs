// Run with node --test benchmarks/Parity/test_cadence.mjs. No GPU is used.
// The fixtures test bookkeeping only. They are never benchmark evidence.
import test from "node:test";
import assert from "node:assert/strict";
import {imageCheck,summarise,sustained,timingOptions} from "./cadence.mjs";

test("timing cannot include video, still readback or telemetry stamps",()=>{
    assert.equal(timingOptions({timings:true},0),null);
    const queued={sustained:"queued"};
    assert.equal(timingOptions(queued,32).batchSize,8);
    assert.equal(timingOptions({sustained:"raf"},32).batchSize,null);
    for(const args of [{batch:"2"},{headed:true},{sustained:"pipelined"},{sustained:"raf",batch:"8"},
        ...[{batch:"1"},{batch:"100"},{batch:"1.3"},{timings:true},{frames:"all"},
            {stills:"0"},{film:true}].map(o=>({...queued,...o}))]){
        assert.throws(()=>timingOptions(args,32));
    }
    assert.throws(()=>timingOptions(queued,0));
});

function pattern(){
    return new Uint8Array(512*4).map((_,i)=>i%4===3?255:((i>>2)%2?25:225));
}
test("a saturated, nearly blank or truncated image cannot qualify",()=>{
    const pixels=pattern();
    const stats=imageCheck(pixels,32,16);
    assert.equal(stats.lumaMean,125);
    assert.equal(stats.lumaSD,100);
    assert.throws(()=>imageCheck(pixels,16,16));
    for(const value of [0,127,255]){
        pixels.fill(value);
        pixels.set([201,222,201,255],0);
        assert.throws(()=>imageCheck(pixels,32,16));
    }
});

test("uneven final batch uses actual wall throughput",()=>{
    const data={mode:"queued",submitMs:[1,1,1,1,1],elapsedMs:30,batchSize:2,
        batches:[[0,2,0,2,10],[2,2,11,13,22],[4,1,23,24,30]]};
    const s=summarise(data);
    assert.equal(s.queuedMsPerFrame,6);
    assert.equal(s.batchDrainMs.worst,9);
    assert.equal(s.batchMeanMsPerFrame.p95,7);
    assert.equal(s.submitMs.median,1);
    assert.throws(()=>summarise({...data,elapsedMs:29}));
    assert.throws(()=>summarise({...data,batches:data.batches.slice(0,2)}));
    data.batches[1][2]=5;
    assert.throws(()=>summarise(data));
});

test("callback slots are estimates and are withheld if idle cadence is unstable",()=>{
    const d={mode:"raf",submitMs:[.5,.4,.7],elapsedMs:88,idleIntervalsMs:Array(24).fill(16),
        rafIntervalsMs:[16,16,48],callbackIntervalsMs:[17,12,52],completionMs:[9,10,75]};
    const s=summarise(d);
    assert.equal(s.callbackIntervalsAbove50Ms,1);
    assert.equal(s.callbackIntervalMs.worstIndex,2);
    assert.equal(s.frameCompletionMs.p95,75);
    assert.equal(s.estimatedSkippedCallbacks,2);
    assert.equal(s.callbackHz,1000/27);
    d.idleIntervalsMs.fill(64,20);
    assert.equal(summarise(d).estimatedSkippedCallbacks,null);
    assert.throws(()=>summarise({...d,callbackIntervalsMs:[16,16]}));
    assert.throws(()=>summarise({...d,completionMs:[1,2,NaN]}));
    assert.throws(()=>summarise({...d,completionMs:[1,2,0]}));
    assert.throws(()=>summarise({...d,submitMs:[-1,2,3]}));
});

async function fixture(t,mode,extra={}){
    const canvas={isConnected:true,remove(){this.isConnected=false},
        getBoundingClientRect:()=>({width:32,height:16})};
    const queue={onSubmittedWorkDone:async()=>{}};
    const sequence={frames:Array.from({length:5},(_,i)=>({camera:[i,0,0,0,0,55]}))};
    const e={stats:new Float32Array(64),canvas,device:{gpu:{queue}},draw(){}};
    e.stats.set([1,1,0,0,0,0,32,16]);
    let counter=0,clock=0,probes=0,waits=0;
    for(const [k,v] of Object.entries({
        requestAnimationFrame:cb=>cb(clock+=16),
        performance:{now:()=>clock+=.01},
        document:{visibilityState:"visible",elementFromPoint:()=>canvas,getElementById:()=>null},
        getComputedStyle:()=>({visibility:"visible",opacity:"1"}),
        crossOriginIsolated:true
    })){
        const old=Object.getOwnPropertyDescriptor(globalThis,k);
        Object.defineProperty(globalThis,k,{value:v,configurable:true});
        t.after(()=>{if(old)Object.defineProperty(globalThis,k,old);else delete globalThis[k]});
    }
    const result=await sustained({config:{mode,batchSize:mode==="queued"?2:null},e,sequence,
        warmup:3,until:4,width:32,height:16,readFrame:async()=>{
            assert.ok(counter===0||counter===5,"Readback inside timed route");
            probes++;
            return pattern();
        },wait:async()=>{waits++;clock+=5},draw:i=>{
            assert.equal(counter++,i);
            e.stats.set(sequence.frames[i].camera,8);
        },...extra});
    assert.equal(result.verifiedFrames,5);
    assert.equal(probes,2);
    assert.equal(result.before.rgbaSha256.length,64);
    assert.equal(result.canvasAttached,mode==="raf");
    assert.equal(waits,mode==="raf"?2:4);
    return result;
}
test("detached throughput uses one drain per batch including a partial tail",async t=>{
    const d=await fixture(t,"queued");
    assert.equal(d.summary.batchDrainMs.n,3);
});
test("attached mode observes every completion and the final callback interval",async t=>{
    const d=await fixture(t,"raf");
    assert.equal(d.summary.frameCompletionMs.n,5);
    assert.equal(d.summary.rafIntervalMs.n,5);
});
test("a stale camera fails the run",async t=>{
    await assert.rejects(fixture(t,"queued",{draw(){}}),/Mismatched camera/);
});
