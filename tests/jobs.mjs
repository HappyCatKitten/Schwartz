// No packages or public listener. Node covers the fallback and failure modes.
// --serve exposes the same fixtures plus a real worker/WebGL test on localhost.
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {readFile} from "node:fs/promises";
import {pathToFileURL} from "node:url";
import {testPageRanges} from "./jobs_web.mjs";

const sdkPath=process.argv[2];
if(!sdkPath)throw new Error("Usage: node tests/jobs.mjs your-sdk.mjs [--serve]");
const counts=Object.create(null),held=new Set();
const page='<!doctype html><meta charset="utf-8"><link rel="icon" href="data:,">'+
    '<title>Schwartz worker test</title><pre id="result">Testing…</pre><script type="module">'+
    'import * as sdk from "/sdk.mjs"; import {testJobs,testPageRanges} from "/jobs_web.mjs";'+
    'const result=document.querySelector("#result");'+
    'try{const data=location.pathname==="/blocked"?await testPageRanges(sdk,location.href):await testJobs(sdk);'+
    'if(location.pathname==="/blocked"&&data.ranges.fallbackReads!==16)throw Error("Expected fallback");'+
    'result.textContent=JSON.stringify(data,null,2);result.dataset.state="passed";}'+
    'catch(e){result.textContent=e.stack;result.dataset.state="failed";}</script>';

const server=createServer(async(req,res)=>{
    const send=(type,data)=>{res.writeHead(200,{"Content-Type":type,"Cache-Control":"no-store"});res.end(data);};
    if(req.url==="/"||req.url==="/blocked"){
        if(req.url==="/blocked")res.setHeader("Content-Security-Policy","worker-src 'none'");
        for(const key of Object.keys(counts))delete counts[key];
        return send("text/html",page);
    }
    if(req.url==="/sdk.mjs")return send("text/javascript",await readFile(sdkPath));
    if(req.url==="/jobs_web.mjs")return send("text/javascript",await readFile(new URL("jobs_web.mjs",import.meta.url)));
    if(req.url==="/counts")return send("application/json",JSON.stringify(counts));
    if(req.url==="/release"){
        for(const finish of held)finish();
        return send("text/plain","ok");
    }
    const key=/^\/range\/([a-z]+)$/.exec(req.url)?.[1];
    const range=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range??"");
    if(!key||!range){res.writeHead(404);res.end();return;}
    const start=Number(range[1]),end=Number(range[2]),n=end-start+1;
    if(n<1||start<0||end>=65536){res.writeHead(416);res.end();return;}
    const count=counts[key]=(counts[key]??0)+1;
    const size=key==="size"&&count>1?65537:65536;
    const version=(key==="tag"||key==="race")&&count>1?"v2":"v1";
    const headers={"Content-Range":"bytes "+start+"-"+(key==="wrong"?end-1:end)+"/"+size,
        "Cache-Control":"no-store"};
    if(key!=="missing"||count===1)headers.ETag='"'+version+'"';
    if(key==="length")headers["Content-Length"]=n+1;
    const body=Buffer.alloc(key==="short"?n-1:key==="large"||key==="length"?n+1:n);
    for(let i=0;i<body.length;i++)body[i]=(17*(start+i)+23)&255;
    const finish=()=>{
        held.delete(finish);
        res.writeHead(key==="ignored"?200:206,headers);
        // Chunked responses exercise the stream limit without Content-Length.
        res.write(body);
        res.end();
    };
    if(["abort","hold","close"].includes(key)){
        held.add(finish);
        res.on("close",()=>held.delete(finish));
    }else if(key==="race"&&count===1)setTimeout(finish,60);
    else finish();
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const base="http://127.0.0.1:"+server.address().port+"/";

async function simulatedWorkers({PageJobs}){
    const original=globalThis.Worker;
    try{
        for(const blocked of [
            class {constructor(){throw new Error("blocked");}},
            class {constructor(){queueMicrotask(()=>this.onerror({}));}terminate(){}}
        ]){
            globalThis.Worker=blocked;
            const pool=new PageJobs({workers:1});
            assert.deepEqual([...await pool.embedded("AAEC").get(1,2)],[1,2]);
            assert.equal(pool.stats().fallbackReads,1);
            pool.close();
        }
        let worker;
        const messages=[];
        globalThis.Worker=class {
            constructor(){worker=this;queueMicrotask(()=>this.onmessage({data:{ready:true}}));}
            postMessage(data){messages.push(data);}
            reply(id,n){this.onmessage({data:{id,reply:{data:Uint8Array.of(n)}}});}
            terminate(){}
        };
        const pool=new PageJobs({workers:1,bytes:2,capacity:4});
        const source=pool.embedded("AAEC".repeat(100000));
        const controller=new AbortController();
        const abort=assert.rejects(source.get(299998,1,controller.signal),{name:"AbortError"});
        const second=source.get(2,1);
        await new Promise(resolve=>setImmediate(resolve));
        assert.equal(messages[0].encoded.length,4);
        controller.abort();
        await abort;
        assert.equal(messages[1].cancel,messages[0].id);
        assert.equal(pool.stats().bytes,1);
        worker.reply(messages[0].id,111);
        await new Promise(resolve=>setImmediate(resolve));
        worker.reply(messages[0].id,222);
        worker.reply(messages[2].id,2);
        worker.reply(messages[2].id,100);
        assert.deepEqual([...(await second)],[2]);
        assert.equal(source.received,1);
        assert.equal(pool.stats().completed,1);
        // A crash after dispatch must not trigger a second request.
        const failed=assert.rejects(pool.source(base+"range/crash").get(0,1),/worker stopped/);
        await new Promise(resolve=>setImmediate(resolve));
        worker.onerror({});
        await failed;
        assert.equal(counts.crash,undefined);
        assert.equal(pool.stats().fallbackReads,0);
        const custom=pool.source({read:(_start,_n,signal)=>new Promise((resolve,reject)=>{
            signal.addEventListener("abort",()=>reject(signal.reason),{once:true});
        })});
        const closed=assert.rejects(custom.get(0,1),{name:"AbortError"});
        pool.close();
        await closed;
        assert.equal(pool.stats().bytes,0);
        await assert.rejects(source.get(3,1),{name:"AbortError"});
        assert.throws(()=>pool.source({}),{name:"AbortError"});
    }finally{
        if(original===undefined)delete globalThis.Worker;
        else globalThis.Worker=original;
    }
}

if(process.argv.includes("--serve"))console.log(base);
else try{
    const sdk=await import(pathToFileURL(sdkPath));
    const result=await testPageRanges(sdk,base);
    assert.equal(result.ranges.fallbackReads,16);
    assert.equal(result.ranges.workerReads,0);
    assert.throws(()=>new sdk.PageJobs({workers:-1}),RangeError);
    assert.throws(()=>new sdk.PageJobs({capacity:0}),RangeError);
    const pool=new sdk.PageJobs({workers:0});
    assert.throws(()=>pool.source({unknown:true}),TypeError);
    const broken=new class extends Blob {slice(){throw new Error("slice failed");}}(["abc"]);
    await assert.rejects(pool.source(broken).get(0,2),/slice failed/);
    assert.equal(pool.stats().bytes,0);
    assert.equal(pool.stats().running,0);
    pool.close();
    await simulatedWorkers(sdk);
    console.log(JSON.stringify(result));
}finally{
    server.close();
    server.closeAllConnections();
}
