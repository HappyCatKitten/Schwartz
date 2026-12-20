// Run node tests/profile.mjs. A controlled WebGL timer simulates delayed results,
// lost contexts and disjoint events that are hard to induce on real hardware.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {execFileSync} from "node:child_process";

const root=new URL("../",import.meta.url);
const python=(code,input)=>JSON.parse(execFileSync("python3",["-B","-c",code],{cwd:root,input}));
const code=readFileSync(new URL("web/profile.js",root),"utf8");
const Profiler=Function("SCHWARTZ_BUDGET",code+"\nreturn GameProfiler;")(
    Object.freeze({cpu_ms_p95:20,geometry_pages:20}));
const contract=python(`
import json
from tools import budgets as b
print(json.dumps(dict(metrics=sorted(b.PEAKS),limits=sorted(b.RUNTIME),capacity=b.MAX_FRAMES)))
`);
assert.deepEqual([...Profiler.counters].sort(),contract.metrics);
assert.equal(Profiler.maxFrames,contract.capacity);
const allLimits=Object.fromEntries(contract.limits.map(k=>[k,k.startsWith("min_")?1:500000]));
Profiler.settings({budget:allLimits});

class Timers {
    QUERY_RESULT_AVAILABLE=1;
    QUERY_RESULT=2;
    CURRENT_QUERY=3;
    disjoint=false;
    lost=false;
    current=null;
    live=new Set();
    sequence=0;
    reads=0;
    createQuery(){
        if(this.denied)return null;
        const q={id:++this.sequence,available:false};
        this.live.add(q);
        return q;
    }
    getQuery(){return this.current;}
    beginQuery(_,q){
        assert.equal(this.current,null,"Nested timer query.");
        this.current=q;
    }
    endQuery(){
        assert.ok(this.current,"No active query.");
        this.current=null;
    }
    getQueryParameter(q,param){
        assert.ok(this.live.has(q));
        if(param===this.QUERY_RESULT_AVAILABLE)return q.available;
        assert.ok(q.available&&param===this.QUERY_RESULT,"Blocking read of an unavailable query.");
        this.reads++;
        return q.id*1000000;
    }
    deleteQuery(q){assert.ok(this.live.delete(q),"Double deletion.");}
    isContextLost(){return this.lost;}
    getParameter(){const v=this.disjoint;this.disjoint=false;return v;}
    resolve(limit=Infinity){
        for(const q of this.live)q.available=q.id<=limit;
    }
}

function engine(){
    const timer={TIME_ELAPSED_EXT:4,GPU_DISJOINT_EXT:5};
    return {
        modules:["profiling","renderer","texture_stream","partition","shadow_pages","radiance","virtual_geometry"],
        device:{timer,gl:new Timers(),queries:[],name:"Test device"},quality:2,
        api:{memory:{buffer:new ArrayBuffer(65536)}},
        stats:[12,60000,10,20,50000,3,640,360],
        geometryStats(){return {resident:17,gpuBytes:54000,uploads:2,pending:1,fallbacks:2,
            faults:0,uploadedBytes:512};},
        textureStats(){return {resident:10,bytes:48012,uploads:2,pending:4,
            fallbacks:0,faults:0,bytesRead:1024};},
        partitionStats(){return {resident:4,bytes:18022,actors:48,proxies:17,pending:1,
            fallbacks:40,faults:0,bytesRead:2048};},
        lightingStats(){return {
            shadowPages:{resident:36,requested:40,drawn:4,hits:32,refreshed:0,evicted:0},
            radiance:{bytes:48000,active:100,occupied:5,updates:1}};}
    };
}
function draw(p,cpu=1){
    p.engine.cpuMs=cpu;
    p.begin();
    p.sample();
    p.end();
}

{
    const e=engine(),d=e.device,old=d.timer;
    for(const options of [null,[],{unknown:4},{capacity:1.5},{capacity:0},{capacity:2049},
        {gpu:1},{budget:null},{budget:{modules:4}},{budget:{draw_calls:0.1}},
        {budget:{min_gpu_samples:2049}},{budget:{cpu_ms_p95:Infinity}},
        {budget:{shadow_pages:NaN}},{budget:{passes:-1}}]){
        assert.throws(()=>new Profiler(e,options));
        assert.equal(d.timer,old);
    }
    const p=new Profiler(e,{capacity:2,budget:{geometry_pages:10}});
    assert.equal(d.timer,null);
    assert.equal(p.report().budget.status,"unavailable");
    for(let i=1;i<=5;i++)draw(p,i);
    const before=p.report();
    assert.equal(before.recorded,5);
    assert.equal(before.gpu.pending,5);
    assert.deepEqual(before.samples.map(r=>r.frame),[4,5]);
    assert.deepEqual(before.samples.map(r=>r.gpu_ms),[null,null]);
    // Late results from the first three frames cannot update newer rows.
    d.gl.resolve(3);
    assert.equal(p.report().metrics.gpu_ms.count,0);
    d.gl.resolve(4);
    assert.deepEqual(p.report().samples.map(r=>r.gpu_ms),[4,null]);
    assert.deepEqual(before.samples.map(r=>r.gpu_ms),[null,null]);
    d.gl.resolve();
    const final=p.stop();
    assert.deepEqual(final.metrics.gpu_ms,{count:2,min:4,max:5,mean:4.5,p50:4,p95:5});
    assert.equal(final.budget.checks.geometry_pages.status,"fail");
    assert.equal(final.budget.checks.cpu_ms_p95.status,"pass");
    assert.equal(d.timer,old);
    assert.equal(d.gl.live.size,0);
}

{
    const e=engine(),gl=e.device.gl,p=new Profiler(e,{budget:{gpu_ms_p95:100}});
    for(let i=0;i<32;i++)draw(p);
    assert.equal(gl.live.size,8);
    assert.equal(p.report().samples.filter(s=>s.gpu_state==="busy").length,24);
    gl.disjoint=true;
    gl.resolve();
    const report=p.report();
    assert.equal(report.gpu.disjointEvents,1);
    assert.equal(report.metrics.gpu_ms.count,0);
    assert.equal(report.budget.status,"unavailable");
    assert.equal(gl.reads,0);
    assert.equal(gl.live.size,0);
    p.begin();p.end(); // thrown draw before sample
    assert.equal(gl.live.size,0);
    assert.equal(p.report().recorded,32);
    gl.current={external:true};
    draw(p);
    assert.ok(gl.current.external);
    gl.current=null;
    gl.denied=true;
    draw(p);
    assert.equal(gl.live.size,0);
    gl.denied=false;
    draw(p);
    gl.lost=true;
    assert.equal(p.report().gpu.pending,0);
    gl.lost=false;
    draw(p);
    assert.equal(gl.live.size,1);
    p.dispose();p.dispose();
    assert.equal(gl.live.size,0);
}

{
    const e=engine(),d=e.device;
    d.queries.push(d.gl.createQuery());
    const p=new Profiler(e,{gpu:false});
    draw(p);
    assert.equal(d.gl.live.size,0);
    assert.equal(p.stop().samples[0].gpu_state,"disabled");
    d.timer=null;
    const q=new Profiler(e,{capacity:1});
    draw(q);
    assert.equal(q.stop().samples[0].gpu_state,"unsupported");
}

{
    const e=engine(),gl=e.device.gl;
    const settings={...allLimits,cpu_ms_p95:19,gpu_ms_p95:18,geometry_pages:16};
    const p=new Profiler(e,{budget:settings});
    for(let i=1;i<=20;i++){draw(p,i);gl.resolve();}
    const report=p.stop();
    assert.equal(report.metrics.cpu_ms.p95,19);
    assert.equal(report.metrics.gpu_ms.p95,19);
    const verdict=python(`
import json,sys
from tools import budgets
limits,profile=json.load(sys.stdin)
print(json.dumps(budgets.evaluate(limits, profile=profile, strict=True)))
`,JSON.stringify([settings,report]));
    assert.deepEqual(report.budget,verdict,"Browser and CLI disagree on a limit.");
    assert.equal(verdict.checks.cpu_ms_p95.status,"pass");
    assert.equal(verdict.checks.gpu_ms_p95.status,"fail");
    assert.equal(verdict.checks.geometry_pages.status,"fail");
}

{
    // One long gap can vanish from p95, especially when it is a delayed reply
    // between two cheap frames. Use a deterministic clock, including ring wrap.
    let now=0;
    const Timed=Function("SCHWARTZ_BUDGET","performance",code+"\nreturn GameProfiler;")(
        {},{now:()=>now});
    const e=engine(),p=new Timed(e,{capacity:24,gpu:false,budget:{
        frame_interval_ms_max:35,frame_interval_ms_p95:18,cpu_ms_max:20,gpu_ms_max:10}});
    draw(p);
    assert.equal(p.report().samples[0].frame_interval_ms,null);
    assert.equal(p.report().budget.checks.frame_interval_ms_max.status,"unavailable");
    for(let i=2;i<=30;i++){now+=i===13?91:16;draw(p,i===17?27:4)}
    const report=p.stop();
    assert.equal(report.gpu.availability,"unavailable");
    assert.deepEqual(report.gpu.states,{disabled:24});
    assert.equal(report.metrics.frame_interval_ms.count,24);
    assert.equal(report.metrics.frame_interval_ms.max,91);
    assert.equal(report.budget.checks.frame_interval_ms_p95.status,"pass");
    assert.equal(report.budget.checks.frame_interval_ms_max.status,"fail");
    assert.equal(report.budget.checks.gpu_ms_max.status,"unavailable");
    assert.deepEqual(report.spikes,{frame_interval_ms:[13],cpu_ms:[17],gpu_ms:[]});
}
{
    const e=engine(),gl=e.device.gl,p=new Profiler(e);
    gl.sequence=-1;
    draw(p);draw(p);
    gl.resolve();
    const report=p.stop();
    assert.equal(report.gpu.availability,"partial");
    assert.deepEqual(report.gpu.states,{quantized:1,ready:1});
    assert.equal(report.samples[0].gpu_ms,null);
    assert.equal(report.metrics.gpu_ms.count,1);
}

console.log("Passed timer lifetime, ring overwrite, unavailable GPU and",contract.limits.length,"runtime checks.");
