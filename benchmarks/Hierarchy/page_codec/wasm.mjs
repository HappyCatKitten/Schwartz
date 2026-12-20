// The probe owns its fixture bytes and verifies each legacy/new page pair
// inside Wasm. Only run() is timed, including CRC checks and mesh allocation.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
const [binary,...files]=process.argv.slice(2);
const {instance}=await WebAssembly.instantiate(readFileSync(binary));
const {memory,reserve,load,run}=instance.exports;
files.forEach((file,i)=>{
    const data=readFileSync(file),pointer=reserve(data.length);
    new Uint8Array(memory.buffer,pointer,data.length).set(data);
    load(i%2);
});
const times=[[],[]],count=run(0);
assert.ok(count>0);
for(let round=0;round<14;round++){
    for(const i of [round%2,1-round%2]){
        const start=process.hrtime.bigint();
        const found=run(i);
        const elapsed=Number((process.hrtime.bigint()-start)/1000n);
        assert.equal(found,count);
        if(round>=3)times[i].push(elapsed);
    }
}
console.log(JSON.stringify(times));
