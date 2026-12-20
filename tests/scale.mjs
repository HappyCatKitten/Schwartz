// CPU checks for the fixed layout, timing boundaries and public result file.
import {strict as assert} from "node:assert";
import {test} from "node:test";
import {execFileSync} from "node:child_process";
import {fileURLToPath} from "node:url";
import {fleet,place,pose,series,summarize} from "../benchmarks/Hierarchy/scale-scene.mjs";

test("festival steps keep each camera and earlier projection stable",()=>{
    const full=fleet(series.district.at(-1)),aspect=16/9;
    for(const n of series.district)assert.deepEqual(fleet(n),full.slice(0,n));
    for(const [i,p] of full.entries()){
        assert(Math.abs(p.u)+p.radius/aspect<1);
        assert(Math.abs(p.v)+p.radius*1.52<1);
        for(const q of full.slice(i+1))
            assert(Math.hypot((p.u-q.u)*aspect,p.v-q.v)>p.radius+q.radius);
    }
});

test("repeated controls use just one type and never expand the detail radius",()=>{
    const manifest={assets:Array.from({length:200},(_,i)=>({slot:56+i}))};
    const scene={
        createActor(kind,position){
            return [this.actors.length+1,kind,0,...position,0,0,0];
        },
        addActor(row){this.actors.push(row);},
        setPartitionBudget(options){this.budget=options;},
        updateActors(){assert(this.actors.every(a=>a.every(Number.isFinite)));}
    };
    for(const [name,counts] of Object.entries(series)){
        for(const size of counts){
            place(scene,manifest,name,size);
            assert.deepEqual(scene.camera,pose);
            assert.equal(scene.actors.length,size);
            assert.equal(new Set(scene.actors.map(a=>a[1])).size,name==="district"?size:1);
            assert.equal(scene.budget.near,name==="district"?96+.8*size:96);
        }
    }
});

test("nearest-rank p95 retains slowest frame and its original index",()=>{
    const values=[100,...Array.from({length:19},(_,i)=>i)];
    assert.deepEqual(summarize(values),{median:9,p95:18,max:100,worstFrame:0});
    assert.equal(values[0],100);
    assert.throws(()=>summarize([0,NaN]));
    assert.throws(()=>summarize([]));
});

test("the three measured launches regenerate all six published series",()=>{
    const script=fileURLToPath(new URL("../benchmarks/Hierarchy/scale_results.py",import.meta.url));
    const output=execFileSync(process.env.PYTHON??"python3",[script],{encoding:"utf8"});
    assert.equal(output.trim().split("\n").length,6);
});
