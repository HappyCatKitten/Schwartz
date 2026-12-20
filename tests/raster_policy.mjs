// Relative queue throughput may select a raster path only with matching proof.
import {strict as assert} from "node:assert";
import {readFileSync} from "node:fs";
import {test} from "node:test";
import {applyRaster,chooseRaster} from "../web/raster-policy.mjs";

const context={hardware:true,adapter:"test GPU",browser:"136",width:768,height:432,
    quality:2,workload:"dense",build:"fixture",cutout:false};
const modes=["indexed","visibility","hybrid"];
const orders=[[0,1,2],[2,1,0],[1,2,0],[0,2,1],[2,0,1],[1,0,2]];
const runs=(times,cutout=false)=>Array.from({length:3},(_,i)=>({...context,correct:true,cutout,
    computeActive:!cutout,launch:"run"+i,batch:8,
    rounds:orders.map(order=>order.filter(j=>!cutout||j!==2)
        .map(j=>({mode:modes[j],wallMs:times[j],submitMs:.05})))
}));
const mode=(data,overrides)=>chooseRaster(data,{...context,...overrides}).mode;

const published=name=>JSON.parse(readFileSync(new URL(
    "../benchmarks/Hierarchy/raster-"+name+".json",import.meta.url)));

test("requires consistent queue benefit over both other candidates",()=>{
    assert.equal(mode(runs([10,8,7])),"hybrid");
    assert.equal(mode(runs([10,7,9])),"visibility");
    assert.equal(mode(runs([10,9.7,9.6])),"indexed");
    assert.equal(mode(runs([10,8,8.2])),"indexed");
    const outlier=runs([10,9,7]);
    for(const round of outlier[1].rounds.slice(0,3))
        round.find(sample=>sample.mode==="hybrid").wallMs=11;
    assert.equal(mode(outlier),"indexed");
});

test("rejects mismatched, partial or failed calibration and unrelated device results",()=>{
    for(const change of [
        {adapter:"other"},{browser:"137"},{hardware:false},{quality:1},{build:"new"},
        {width:1024},{height:400},{workload:"cutout"},{cutout:true}
    ])assert.equal(mode(runs([10,8,7]),change),"indexed");
    for(const change of [
        {correct:false},{computeActive:false},{hardware:false},{batch:2},
        {rounds:[]},{launch:"run1"},{adapter:"other"}
    ]){
        const data=runs([10,8,7]);
        Object.assign(data[2],change);
        assert.equal(mode(data),"indexed");
    }
    const short=runs([10,8,7]);
    assert.equal(mode(short.slice(0,2)),"indexed");
    short[2].rounds[0][0].wallMs=NaN;
    assert.equal(mode(short),"indexed");
    const biased=runs([10,8,7]);
    biased[0].rounds.fill(biased[0].rounds[0]);
    assert.equal(mode(biased),"indexed");
});

test("alpha-tested geometry cannot enable software coverage",()=>{
    const match=runs([10,7],true);
    assert.equal(mode(match,{cutout:true}),"visibility");
    assert.equal(mode(match),"indexed");
    assert.equal(mode(runs([10,8,7]),{cutout:true}),"indexed");
});

test("host application releases stale compute and visibility modes on fallback",()=>{
    const engine={backend:"webgpu",device:{name:context.adapter},modules:["microtriangles"],quality:2,
        canvas:{width:768,height:432},
        setVisibilityBuffer(enabled){this.visibility=enabled;},
        setMicroTriangles(enabled){this.compute=enabled;}
    };
    const data=runs([10,9,7]);
    const apply=()=>applyRaster(engine,data,context);
    assert.equal(apply().mode,"hybrid");
    assert(engine.visibility&&engine.compute);
    engine.canvas.width=960;
    assert.equal(apply().mode,"indexed");
    assert(!engine.visibility&&!engine.compute);
    engine.canvas.width=768;
    engine.modules.push("surfaces");
    assert.equal(apply().mode,"indexed");
    engine.backend="webgl2";
    assert.equal(apply().mode,"indexed");
});

test("published launches reproduce the gate and the same-build software fallback",()=>{
    const amd=published("amd"),software=published("software");
    assert.equal(amd.runs.length,16*3);
    assert.equal(software.runs.length,5);
    assert.deepEqual(amd.builds,software.builds);
    assert.equal(new Set(amd.runs.map(r=>r.launch)).size,3);
    for(const run of [...amd.runs,...software.runs]){
        assert(run.correct);
        assert.equal(run.build,amd.builds[run.cutout?"foliage":"opaque"].build);
        for(const check of Object.values(run.checks)){
            assert(check.valid);
            assert.equal(check.channels.tags.peak,0);
        }
        if(run.cutout){
            assert(!run.computeActive);
            assert.match(run.bypass,/cutout/i);
        }else{
            const hybrid=run.checks.hybrid;
            assert(hybrid.idsEqual&&run.computeActive);
            assert.equal(hybrid.channels.base.peak,0);
            assert.equal(hybrid.channels.normals.peak,0);
        }
    }
    const selected=new Set(["textured-4","textured-8","textured-16","textured-24","foliage-8","foliage-16"]);
    for(const [name,measured] of Object.entries(amd.measured)){
        const evidence=amd.runs.filter(row=>row.workload===name);
        const live=evidence[0];
        const engine={backend:"webgpu",device:{name:live.adapter},modules:live.cutout?["surfaces"]:[],
            canvas:{width:live.width,height:live.height},quality:live.quality,
            setVisibilityBuffer(enabled){this.visibility=enabled;},
            setMicroTriangles(enabled){this.hybrid=enabled;}};
        const choice=applyRaster(engine,evidence,live);
        assert.equal(choice.mode,measured.mode);
        assert.equal(engine.visibility,selected.has(name));
        assert.equal(engine.hybrid,false);
    }
    for(const run of software.runs){
        assert(!run.hardware);
        assert.match(run.adapter,/swiftshader/i);
        assert.equal(run.fallback.mode,"indexed");
        assert(run.fallback.check.valid);
        assert(Object.values(run.fallback.check.channels).every(c=>c.peak===0));
        const evidence=amd.runs.filter(row=>row.workload===run.workload);
        assert.equal(chooseRaster(evidence,run).mode,"indexed");
    }
});
