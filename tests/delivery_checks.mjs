// CPU-only admission, corruption, contention and cancellation checks. Run
// against the same compiled SDK and archives used for the WebGPU route.
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {setImmediate as tick} from "node:timers/promises";
import {gzipSync} from "node:zlib";
import {createHash} from "node:crypto";

const dir=resolve(process.argv[2]??"dist/tide");
const sdk=await import(pathToFileURL(join(dir,"sdk.mjs")));
globalThis.devicePixelRatio=1;
sdk.Schwartz.prototype.chooseDevice=async function(){
    this.device={linkPrograms(){},loadTextures(){},dispose(){},imports:new Proxy({},{get:()=>()=>0})};
    this.backend="headless";
};
const e=await sdk.createEngine({width:640,height:360},0,{backend:"webgpu"});
const ports=[["bezel","scmesh"],["dial","sctex"],["city","scpart"]];
const reject=signal=>new Promise((_,no)=>signal.addEventListener("abort",()=>no(signal.reason),{once:true}));
const digest=data=>createHash("sha256").update(data).digest("hex");
try{
    for(const [name,extension] of ports){
        const index=JSON.parse(await readFile(join(dir,name+".json")));
        const data=await readFile(join(dir,name+".scd"));
        const raw=await readFile(join(dir,name+"."+extension));
        const first=await e.validateDelivery(new Blob([data]),index);
        assert.equal(first.bytes,raw.length);
        const old=e.deliveryStats();
        await assert.rejects(e.validateDelivery(data.subarray(1),index));
        const forged=Buffer.from(data);
        forged[forged.length-4]^=1;
        await assert.rejects(e.validateDelivery(forged,index));
        await assert.rejects(e.validateDelivery(data,{...index,parts:[[-1,1,digest(data)]]}));
        await assert.rejects(e.validateDelivery("https://invalid.example",index));
        await assert.rejects(e.validateDelivery(data,index,AbortSignal.abort()),{name:"AbortError"});
        assert.deepEqual(e.deliveryStats(),old,"Verification disturbed active cache");
        const source=e.deliverySource(data,{index});
        const split=index.parts[0][0];
        assert.deepEqual(await source.get(split-13,780),new Uint8Array(raw.subarray(split-13,split+767)));
        // A caller cannot poison the cached block.
        const one=await source.get(split,20);
        one.fill(0);
        assert.deepEqual(await source.get(split,20),new Uint8Array(raw.subarray(split,split+20)));
        source.close();
        assert.equal(e.deliveryStats().cacheBytes,0);
    }
    const raw=new Uint8Array(69000).fill(18);
    const gzip=new Uint8Array(gzipSync(raw));
    const tuple=[raw.length,gzip.length,digest(raw)];
    const index={version:1,kind:"texture",size:2*raw.length,bytes:2*gzip.length,
        parts:[tuple,tuple],sha256:digest(Buffer.concat([raw,raw]))};
    const regions=[{center:[0,0,-10],radius:1}];
    const make=read=>e.deliverySource({size:index.bytes,read},{index,regions});
    for(const invalid of [{retries:5},{prefetchPages:-1},{cacheBytes:1.5},{lookAhead:NaN},{retryMs:0},{other:0}])
        assert.throws(()=>e.setDeliveryBudget(invalid));
    e.setDeliveryBudget({retries:2,retryMs:1});
    let hits=0,release;
    const source=make(async(_at,_n,signal)=>{
        hits++;
        return Promise.race([reject(signal),new Promise(resolve=>{release=resolve})]);
    });
    const abort=new AbortController();
    const cancelled=source.get(0,30,abort.signal);
    const readers=Array.from({length:32},()=>source.get(0,40));
    abort.abort();
    await assert.rejects(cancelled,{name:"AbortError"});
    assert.equal(hits,1);
    release(gzip);
    for(const bytes of await Promise.all(readers))assert.deepEqual(bytes,raw.slice(0,40));
    assert.equal(hits,1,"Duplicate range storm");
    source.close();
    hits=0;
    const missing=make(()=>{hits++;throw new Error("Missing range")});
    await assert.rejects(missing.get(0,64),/Missing range/);
    assert.equal(hits,3);
    await assert.rejects(missing.get(0,64),/cooldown/);
    assert.equal(hits,3);
    missing.close();
    hits=0;
    const wrong=make(()=>{hits++;return new Uint8Array(gzip.length)});
    await assert.rejects(wrong.get(0,64));
    assert.equal(hits,1,"Integrity failures should not retry");
    wrong.close();
    const bomb=Buffer.concat([gzip,gzip]);
    const tiny=tuple.slice();tiny[0]=gzip.length+1;
    await assert.rejects(e.validateDelivery(bomb,{...index,parts:[tiny,tiny],size:tiny[0]*2}),/Oversized/);
    hits=0;
    const stale=make((_at,_n,signal)=>{hits++;return reject(signal)});
    const ahead=[0,0,0,0,0,50],behind=[0,0,0,Math.PI,0,50];
    for(let i=0;i<32;i++){
        e.delivery.frame(i%2?behind:ahead);
        await tick();
    }
    assert(hits>0&&hits<=4,"Camera oscillation caused a request storm");
    assert.equal(e.deliveryStats().inFlight,0);
    stale.close();
    assert.equal(e.jobStats().mode,"fallback");
    assert(e.jobStats().fallbackReads>0);
    console.log("Offline validation, bounded expansion, queue sharing, retry, cancellation and hysteresis passed.");
}finally{e.dispose()}
