// Measure CPU work inside WebAssembly on the same camera path. The GPU
// interface is intentionally a stub. This is not a displayed FPS benchmark.
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";

const file=process.argv[2]||"target/wasm32-unknown-unknown/release/schwartz.wasm";
const cycles=Number(process.argv[3]||5);
// Complete the eight-phase temporal jitter sequence on every repetition.
const frames=Math.ceil(Number(process.argv[4]||360)/8)*8;
assert(Number.isSafeInteger(frames)&&frames>0&&Number.isSafeInteger(cycles)&&cycles>0);
const ignore=()=>{};
const gpu=Object.fromEntries(["program","mesh","release","target","submit","pass","draws","finish","light_grid"].map(key=>[key,ignore]));
const bytes=await readFile(file);
const start=performance.now();
const { instance }=await WebAssembly.instantiate(bytes,{gpu});
const api=instance.exports;
api.init(0);
const actors=api.read_scene();
const ptr=api.transfer(256);
const view=()=>new Float32Array(api.memory.buffer,ptr,64);
const camera=Array.from(view().slice(40,46));
const initMs=performance.now()-start;
const header=new Float32Array([1280,720,2,0,0,0,1,0,0,0,0,...camera,0]);
function round(v){return Math.round(v*1000)/1000;}
const runs=[];
function measure(mode){
    api.play(mode);
    api.rewind_effects();
    const t0=performance.now();
    let sum=0;
    for(let i=0;i<frames;i++) {
        const b=view();
        b.fill(0);
        b.set(header);
        b[29]=mode===0?1:0;
        b[30]=i/frames;
        b[21]=Math.sin(i/120)*0.82;
        b[22]=Math.cos(i/37)*0.12;
        b[25]=mode===1&&i%60===13?1:0;
        api.frame(1/60);
        sum+=view()[1];
    }
    const ms=(performance.now()-t0)/frames;
    assert(sum>0);
    return {ms,sum};
}
for(const mode of [0,1]){
    const samples=[];
    let checksum=0;
    measure(mode);
    for(let i=0;i<cycles;i++){
        const {ms,sum}=measure(mode);
        if(i>0)assert.equal(sum,checksum,"draw counts must be deterministic");
        checksum=sum;
        samples.push(ms);
    }
    samples.sort((a,b)=>a-b);
    runs.push({mode:mode?"simulation":"camera",frames,medianCpuMs:round(samples[Math.floor(cycles/2)]),
        samplesMs:samples.map(round),totalTriangles:checksum});
}
console.log(JSON.stringify({file,bytes:bytes.length,initMs:round(initMs),actors,wasmMemory:api.memory.buffer.byteLength,runs}));
